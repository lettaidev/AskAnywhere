<#
.SYNOPSIS
  Memory of the running AskAnywhere process tree (core + WebView2 children).
.DESCRIPTION
  Reports per process: private working set (Task Manager "Memory"), working set, private
  bytes (commit). Gate: core private working set < 50 MB; total ≤ 120 MB (aim ≤ 100 MB).
.EXAMPLE
  ./tools/measure-memory.ps1 -WaitSeconds 600   # idle 10 min, then measure
#>
param(
  [int]$WaitSeconds = 0,
  [string]$ProcessName = 'askanywhere'
)
$ErrorActionPreference = 'Stop'

if ($WaitSeconds -gt 0) { Start-Sleep -Seconds $WaitSeconds }

$core = Get-Process -Name $ProcessName | Select-Object -First 1
$all = Get-CimInstance Win32_Process
$perf = @{}
Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | ForEach-Object { $perf[[int]$_.IDProcess] = $_ }

# Walk the process tree from the core process (WebView2 processes are descendants).
$tree = [System.Collections.Generic.List[object]]::new()
$queue = [System.Collections.Generic.Queue[int]]::new()
$queue.Enqueue($core.Id)
while ($queue.Count -gt 0) {
  $procId = $queue.Dequeue()
  $proc = $all | Where-Object ProcessId -eq $procId
  if ($proc) { $tree.Add($proc) }
  $all | Where-Object ParentProcessId -eq $procId | ForEach-Object { $queue.Enqueue([int]$_.ProcessId) }
}

$mb = 1MB
$rows = foreach ($p in $tree) {
  $counters = $perf[[int]$p.ProcessId]
  [pscustomobject]@{
    Name          = $p.Name
    PID           = $p.ProcessId
    PrivateWS_MB  = if ($counters) { [math]::Round($counters.WorkingSetPrivate / $mb, 1) } else { $null }
    WorkingSet_MB = [math]::Round($p.WorkingSetSize / $mb, 1)
    Commit_MB     = [math]::Round($p.PrivatePageCount / $mb, 1)
  }
}
$rows | Format-Table -AutoSize | Out-String

if (@($rows | Where-Object { $null -eq $_.PrivateWS_MB }).Count -gt 0) {
  Write-Warning 'Private WS perf counters missing for some processes; totals below are incomplete.'
}
$coreRow = $rows | Where-Object PID -eq $core.Id
$total = ($rows | Measure-Object PrivateWS_MB -Sum).Sum
$commit = ($rows | Measure-Object Commit_MB -Sum).Sum
"Core private WS: {0} MB, commit {1} MB (gate < 50)" -f $coreRow.PrivateWS_MB, $coreRow.Commit_MB
"Total private WS: {0} MB across {1} processes (gate <= 120, aim <= 100)" -f [math]::Round($total, 1), $rows.Count
# Private WS is trimmed while WebView2 is at memory level LOW; commit shows what can page back in.
"Total commit: {0} MB" -f [math]::Round($commit, 1)
