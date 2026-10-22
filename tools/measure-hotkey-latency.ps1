<#
.SYNOPSIS
  Hotkey → popup-visible latency (gate) and hotkey → popup-ready latency (includes reading
  the selection) plus focus success over N warm runs.
.DESCRIPTION
  Injects Ctrl+Alt+Space, waits, injects Esc (dismiss), N times; then parses the app log
  for "popup visible" (visible_ms, gate), "popup shown" (activation outcome) and "popup first
  frame" (ready latency) lines written during the run. Gate: visible p95 < 200 ms, focus 50/50.

  WARNING: drives the real keyboard for ~N seconds; do not type meanwhile. Put Notepad (or
  -BaseProcessName) in front first. The hotkey is sent only while that app is in front and
  Esc only while the popup is; otherwise the run stops.
.EXAMPLE
  ./tools/measure-hotkey-latency.ps1 -Runs 50 -StartDelaySeconds 5
#>
param(
  [int]$Runs = 50,
  [int]$ShowWaitMs = 900,
  [int]$HideWaitMs = 400,
  [int]$StartDelaySeconds = 5,
  [string]$BaseProcessName = 'notepad',
  [string]$ProcessName = 'askanywhere',
  [string]$LogPath = (Join-Path $env:LOCALAPPDATA 'com.askanywhere.app\logs\askanywhere.log')
)
$ErrorActionPreference = 'Stop'

Add-Type -Namespace AskAnywhereTools -Name Keys -MemberDefinition @'
[DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, System.UIntPtr extra);
[DllImport("user32.dll")] public static extern System.IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(System.IntPtr h, out uint pid);
'@
# Keys are only sent when the expected app is in front, so nothing leaks into another window.
function Get-ForegroundProcessName {
  $fgPid = 0
  [void][AskAnywhereTools.Keys]::GetWindowThreadProcessId([AskAnywhereTools.Keys]::GetForegroundWindow(), [ref]$fgPid)
  (Get-Process -Id $fgPid -ErrorAction SilentlyContinue).ProcessName
}
$KEYUP = 0x2
function Send-Chord([byte[]]$Vks) {
  foreach ($vk in $Vks) { [AskAnywhereTools.Keys]::keybd_event($vk, 0, 0, [UIntPtr]::Zero) }
  [array]::Reverse($Vks)
  foreach ($vk in $Vks) { [AskAnywhereTools.Keys]::keybd_event($vk, 0, $KEYUP, [UIntPtr]::Zero) }
}
$VK_CONTROL = 0x11; $VK_MENU = 0x12; $VK_SPACE = 0x20; $VK_ESCAPE = 0x1B

if (-not (Test-Path $LogPath)) { throw "Log not found: $LogPath (is the app running?)" }
"Focus a harmless window now; starting in $StartDelaySeconds s..."
Start-Sleep -Seconds $StartDelaySeconds
$startLine = (Get-Content $LogPath).Count

$baseApp = Get-ForegroundProcessName
if ($baseApp -ne $BaseProcessName) { throw "Foreground is '$baseApp', expected '$BaseProcessName'; nothing sent." }
$completed = 0
for ($i = 1; $i -le $Runs; $i++) {
  if ((Get-ForegroundProcessName) -ne $BaseProcessName) { Write-Warning "Run ${i}: $BaseProcessName lost focus; stopping."; break }
  Send-Chord @($VK_CONTROL, $VK_MENU, $VK_SPACE)
  Start-Sleep -Milliseconds $ShowWaitMs
  if ((Get-ForegroundProcessName) -ne $ProcessName) { Write-Warning "Run ${i}: popup not in front; stopping without Esc."; break }
  Send-Chord @($VK_ESCAPE)
  Start-Sleep -Milliseconds $HideWaitMs
  $completed = $i
}
Start-Sleep -Seconds 1

$lines = Get-Content $LogPath | Select-Object -Skip $startLine
$latencies = foreach ($l in $lines) {
  if ($l -match 'popup first frame .*latency_ms=([\d.]+)') { [double]$Matches[1] }
}
$visible = foreach ($l in $lines) {
  if ($l -match 'popup visible .*visible_ms=([\d.]+)') { [double]$Matches[1] }
}
$outcomes = foreach ($l in $lines) { if ($l -match 'popup shown .*outcome=(\w+)') { $Matches[1] } }
$webviewFocused = @($lines | Where-Object { $_ -match 'popup first frame .*webview_focused=true' }).Count

function Get-Percentile([double[]]$Sorted, [double]$Pct) {
  if ($Sorted.Count -eq 0) { return 0 }
  $rank = [math]::Ceiling($Pct / 100 * $Sorted.Count)
  $Sorted[[math]::Max(1, $rank) - 1]
}
$sorted = [double[]]($latencies | Sort-Object)
$visibleSorted = [double[]]($visible | Sort-Object)

"Runs: $completed of $Runs | shows logged: $(@($outcomes).Count) | frames logged: $($sorted.Count)"
# Cold case only if the popup sat hidden for a long time (e.g. 10 min) before this run.
if (@($latencies).Count -gt 0) { "First run latency: {0:N1} ms" -f @($latencies)[0] }
"Visible ms  p50={0:N1}  p95={1:N1}  max={2:N1}  (gate p95 < 200)" -f (Get-Percentile $visibleSorted 50), (Get-Percentile $visibleSorted 95), ($visibleSorted | Select-Object -Last 1)
"Ready ms    p50={0:N1}  p95={1:N1}  max={2:N1}  (incl. selection capture; info)" -f (Get-Percentile $sorted 50), (Get-Percentile $sorted 95), ($sorted | Select-Object -Last 1)
"Activation: " + (($outcomes | Group-Object | ForEach-Object { "$($_.Name)=$($_.Count)" }) -join ', ')
"WebView focused at first frame: $webviewFocused/$($sorted.Count) (target: all runs)"
