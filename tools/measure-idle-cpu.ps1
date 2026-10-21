<#
.SYNOPSIS
  Idle CPU of the AskAnywhere process tree over a sampling window.
.DESCRIPTION
  Sums CPU time of the core process and all WebView2 descendants at the start and end of
  the window. Reports average % of one logical core (target: ~0).
.EXAMPLE
  ./tools/measure-idle-cpu.ps1 -Seconds 60
#>
param(
  [int]$Seconds = 60,
  [string]$ProcessName = 'askanywhere'
)
$ErrorActionPreference = 'Stop'

function Get-TreeIds([int]$RootId) {
  $all = Get-CimInstance Win32_Process
  $ids = [System.Collections.Generic.List[int]]::new()
  $queue = [System.Collections.Generic.Queue[int]]::new()
  $queue.Enqueue($RootId)
  while ($queue.Count -gt 0) {
    $procId = $queue.Dequeue()
    $ids.Add($procId)
    $all | Where-Object ParentProcessId -eq $procId | ForEach-Object { $queue.Enqueue([int]$_.ProcessId) }
  }
  $ids
}

function Get-CpuSeconds([int[]]$Ids) {
  $sum = 0.0
  foreach ($procId in $Ids) {
    $p = Get-Process -Id $procId -ErrorAction SilentlyContinue
    if ($p) { $sum += $p.TotalProcessorTime.TotalSeconds }
  }
  $sum
}

$core = Get-Process -Name $ProcessName | Select-Object -First 1
$ids = Get-TreeIds $core.Id
$before = Get-CpuSeconds $ids
$coreBefore = $core.TotalProcessorTime.TotalSeconds
Start-Sleep -Seconds $Seconds
$after = Get-CpuSeconds $ids
$core.Refresh()
$coreAfter = $core.TotalProcessorTime.TotalSeconds

"Window: {0}s, processes: {1}" -f $Seconds, $ids.Count
"Core CPU: {0:N3}% of one core ({1:N3}s)" -f (100 * ($coreAfter - $coreBefore) / $Seconds), ($coreAfter - $coreBefore)
"Tree CPU: {0:N3}% of one core ({1:N3}s)" -f (100 * ($after - $before) / $Seconds), ($after - $before)
