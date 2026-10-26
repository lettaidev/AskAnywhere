<#
.SYNOPSIS
  Looks for canary strings in every place AskAnywhere or Windows may write to disk.
.DESCRIPTION
  Manual half of the privacy canary (the automated half is
  crates/askanywhere-core/tests/log_privacy_canary_test.rs). Use a fresh canary for the
  selected text, a typed question and a test API key, run the app through capture, answer,
  follow-up, history on/off, export, an error (wrong key) and Quit, then scan:
  settings (+ .bak/.tmp), logs, history, WebView2 user data, crash dumps and WER queues.
  Matches UTF-8, UTF-16LE and base64. History is DPAPI-encrypted, so a hit there is a
  failure too. Exit code 1 when anything is found, 2 when a file or folder could not be read.
  After a screen-area capture, add -Images (and use text visible in the captured area as a
  canary): screen areas live in memory only, so a base64 PNG/JPEG or an image data URL on
  disk is a hit too (check the file: it may be an unrelated image the WebView cached).
.EXAMPLE
  ./tools/privacy-canary-scan.ps1 -Canary 'CanaryText-41f7', 'sk-canary-9c2e'
.EXAMPLE
  ./tools/privacy-canary-scan.ps1 -Canary 'CanaryText-41f7' -Images
#>
param(
  [Parameter(Mandatory)][string[]]$Canary,
  [string]$BundleId = 'com.askanywhere.app',
  [switch]$Images
)
$ErrorActionPreference = 'Stop'

# The app's own folders must be read completely; the system crash folders are best effort
# (parts of ProgramData\WER need admin rights).
$appRoots = @((Join-Path $env:APPDATA $BundleId), (Join-Path $env:LOCALAPPDATA $BundleId))
$systemRoots = @(
  (Join-Path $env:LOCALAPPDATA 'CrashDumps'),
  (Join-Path $env:LOCALAPPDATA 'Microsoft\Windows\WER'),
  (Join-Path $env:ProgramData 'Microsoft\Windows\WER')
)
$roots = @($appRoots + $systemRoots) | Where-Object { Test-Path $_ }

$patterns = foreach ($c in $Canary) {
  [pscustomobject]@{ Name = "$c (utf-8)"; Bytes = [Text.Encoding]::UTF8.GetBytes($c) }
  [pscustomobject]@{ Name = "$c (utf-16)"; Bytes = [Text.Encoding]::Unicode.GetBytes($c) }
  # Base64 at all three alignments; the edge characters depend on the neighbouring bytes.
  foreach ($pad in '', 'x', 'xy') {
    $b64 = [Convert]::ToBase64String([Text.Encoding]::UTF8.GetBytes($pad + $c))
    $core = $b64.Substring(4, $b64.Length - 8)
    [pscustomobject]@{ Name = "$c (base64)"; Bytes = [Text.Encoding]::ASCII.GetBytes($core) }
  }
}
if ($Images) {
  # Image data URLs, and the base64 start of a PNG / JPEG file.
  $patterns += foreach ($marker in 'data:image/png;base64,', 'data:image/jpeg;base64,', 'iVBORw0KGgo', '/9j/4') {
    [pscustomobject]@{ Name = "image ($marker)"; Bytes = [Text.Encoding]::ASCII.GetBytes($marker) }
  }
}

function Test-Contains([byte[]]$Data, [byte[]]$Needle) {
  $last = $Data.Length - $Needle.Length
  for ($i = [Array]::IndexOf($Data, $Needle[0]); $i -ge 0 -and $i -le $last; $i = [Array]::IndexOf($Data, $Needle[0], $i + 1)) {
    $match = $true
    for ($j = 1; $j -lt $Needle.Length; $j++) {
      if ($Data[$i + $j] -ne $Needle[$j]) { $match = $false; break }
    }
    if ($match) { return $true }
  }
  $false
}

$hits = 0
$files = 0
$skipped = 0
$unreadableSystem = 0
foreach ($root in $roots) {
  $strict = $appRoots -contains $root
  $listErrors = @()
  $found = Get-ChildItem -LiteralPath $root -Recurse -File -Force -ErrorAction SilentlyContinue -ErrorVariable listErrors
  foreach ($e in $listErrors) {
    if ($strict) { $skipped++; Write-Warning "not listed: $($e.TargetObject)" } else { $unreadableSystem++ }
  }
  $found | ForEach-Object {
    $files++
    $path = $_.FullName
    # Quit AskAnywhere first: a running app holds its log and WebView2 files open.
    try { $data = [IO.File]::ReadAllBytes($path) } catch {
      if ($strict) { $skipped++; Write-Warning "skipped (locked): $path" } else { $unreadableSystem++ }
      return
    }
    foreach ($p in $patterns) {
      if (Test-Contains $data $p.Bytes) {
        $hits++
        "FOUND $($p.Name): $path"
      }
    }
  }
}

"Scanned {0} files under: {1}" -f $files, ($roots -join '; ')
if ($unreadableSystem -gt 0) { "Note: $unreadableSystem system crash-report item(s) need admin rights to read" }
if ($hits -gt 0) { "FAIL: $hits hit(s)"; exit 1 }
if ($skipped -gt 0) { "INCOMPLETE: $skipped file(s)/folder(s) not read (quit AskAnywhere, rerun)"; exit 2 }
'PASS: no canary found'
exit 0
