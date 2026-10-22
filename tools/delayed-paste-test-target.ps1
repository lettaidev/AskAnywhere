<#
.SYNOPSIS
  Paste target that reads the clipboard late (default 1 s after Ctrl+V), like apps that
  paste asynchronously.
.DESCRIPTION
  Select text in the box, press Ctrl+Alt+Space, run a command, then Replace or Insert below.
  Pass: the box receives the AI result (not your previous clipboard), and afterwards Ctrl+V
  in any app pastes your previous clipboard again.
  With -DelayMs above 3000 the read comes after AskAnywhere's restore ceiling: expect the
  previous clipboard to be pasted (documented limit).
  Ctrl+Shift+C also copies (as in terminals), for testing the Ctrl+Shift+C capture path.
.EXAMPLE
  powershell -File tools/delayed-paste-test-target.ps1 -DelayMs 1000
#>
param([int]$DelayMs = 1000)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Windows.Forms

$form = New-Object Windows.Forms.Form -Property @{
  Text = "Delayed paste test target ($DelayMs ms)"; Width = 560; Height = 320
}
$status = New-Object Windows.Forms.Label -Property @{ Dock = 'Bottom'; Height = 24 }
$box = New-Object Windows.Forms.TextBox -Property @{
  Multiline = $true; Dock = 'Fill'; ScrollBars = 'Vertical'
  Font = New-Object Drawing.Font('Segoe UI', 11)
  Text = "Select some of this text and press Ctrl+Alt+Space."
}
$timer = New-Object Windows.Forms.Timer -Property @{ Interval = [Math]::Max(1, $DelayMs) }

$timer.Add_Tick({
  $timer.Stop()
  $text = [Windows.Forms.Clipboard]::GetText()
  $box.SelectedText = $text
  $status.Text = "Read clipboard $DelayMs ms after Ctrl+V: $($text.Length) chars"
})
$box.Add_KeyDown({
  param($sender, $e)
  if ($e.Control -and -not $e.Shift -and $e.KeyCode -eq 'V') {
    $e.SuppressKeyPress = $true
    $status.Text = "Ctrl+V received; reading in $DelayMs ms..."
    $timer.Start()
  } elseif ($e.Control -and $e.Shift -and $e.KeyCode -eq 'C') {
    $e.SuppressKeyPress = $true
    if ($box.SelectionLength -gt 0) { [Windows.Forms.Clipboard]::SetText($box.SelectedText) }
  }
})

$form.Controls.Add($box)
$form.Controls.Add($status)
[void]$form.ShowDialog()
