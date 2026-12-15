# Dumps the UI Automation tree of a running process' visible windows.
# Used to drive the real Windows Live Messenger client for reference captures.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\inspect-ui.ps1 -ProcessName msnmsgr [-Depth 12]

param(
  [string]$ProcessName = "msnmsgr",
  [int]$Depth = 12,
  [switch]$Launch,
  [int]$WaitSeconds = 8
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes
Add-Type -AssemblyName WindowsBase

$proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
if (-not $proc) {
  if (-not $Launch) { throw "process '$ProcessName' is not running" }
  Start-Process "C:\Program Files (x86)\Windows Live\Messenger\msnmsgr.exe"
  Start-Sleep -Seconds $WaitSeconds
  $proc = Get-Process -Name $ProcessName -ErrorAction SilentlyContinue | Select-Object -First 1
  if (-not $proc) { throw "process did not start" }
}

$walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker

function Show-Node {
  param($node, $level)

  if ($level -gt $Depth) { return }
  if ($null -eq $node) { return }

  try {
    $current = $node.Current
  } catch {
    return
  }

  $pats = @()
  foreach ($p in @(
      [System.Windows.Automation.ValuePattern]::Pattern,
      [System.Windows.Automation.InvokePattern]::Pattern,
      [System.Windows.Automation.SelectionItemPattern]::Pattern,
      [System.Windows.Automation.TogglePattern]::Pattern,
      [System.Windows.Automation.ExpandCollapsePattern]::Pattern)) {
    $obj = $null
    if ($node.TryGetCurrentPattern($p, [ref]$obj)) { $pats += $p.ProgrammaticName -replace "PatternIdentifiers.Pattern", "" }
  }

  $rect = $current.BoundingRectangle
  $indent = "  " * $level
  $line = "{0}{1} | name='{2}' | id='{3}' | class='{4}' | enabled={5} | offscreen={6} | rect={7},{8} {9}x{10} | {11}" -f `
    $indent, $current.ControlType.ProgrammaticName, $current.Name, $current.AutomationId, $current.ClassName,
    $current.IsEnabled, $current.IsOffscreen,
    [int]$rect.X, [int]$rect.Y, [int]$rect.Width, [int]$rect.Height, ($pats -join ",")
  Write-Output $line

  $child = $walker.GetFirstChild($node)
  while ($null -ne $child) {
    Show-Node -node $child -level ($level + 1)
    try { $child = $walker.GetNextSibling($child) } catch { break }
  }
}

$condition = New-Object System.Windows.Automation.PropertyCondition(
  [System.Windows.Automation.AutomationElement]::ProcessIdProperty, $proc.Id)
$windows = [System.Windows.Automation.AutomationElement]::RootElement.FindAll(
  [System.Windows.Automation.TreeScope]::Children, $condition)

Write-Output "process: $($proc.Id)  top-level automation elements: $($windows.Count)"
foreach ($w in $windows) {
  Show-Node -node $w -level 0
  Write-Output "----"
}
