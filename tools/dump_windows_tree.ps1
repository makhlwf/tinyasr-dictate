# The window's accessibility tree as a UI Automation client sees it.
#
# This is not the tree NVDA reads: NVDA reads MSAA, and tools/dump_windows_msaa.ps1 is that one.
# This file is kept because a UIA client asks a different question, and the two trees disagreeing is
# information about the app, not noise.
#
# This used to walk MSAA (IAccessible) through oleacc, declared by hand as COM interop. That was the
# wrong instrument: three separate runs died inside the interop - a signed id that would not convert
# to unsigned, then a __ComObject proxy PowerShell refused to cast to Accessibility.IAccessible - and
# each failure was about PowerShell and COM, not about the app.
#
# UI Automation is the same information through a managed API: AutomationElement, TreeScope, and
# Current.Name / Current.ControlType / Current.IsOffscreen / Current.IsKeyboardFocusable. No interop,
# no cast, nothing to convert. It is also what NVDA actually asks for first on Windows.
#
# The properties are read one at a time and a failed read becomes an empty value rather than an
# exception: a control that cannot answer a question is a fact worth having, not a reason to stop.
#
# Usage: dump_windows_tree.ps1 -Exe path\to\tinyasr-dictate.exe -Output tree.xml [-Seconds 90]

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Output,
    [int]$Seconds = 90
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName UIAutomationClient
Add-Type -AssemblyName UIAutomationTypes

$script:ControlTypes = @{
    "ControlType.Button" = "push button"; "ControlType.CheckBox" = "check box"
    "ControlType.ComboBox" = "combo box"; "ControlType.Edit" = "entry"
    "ControlType.Hyperlink" = "link"; "ControlType.Image" = "graphic"
    "ControlType.List" = "list"; "ControlType.ListItem" = "list item"
    "ControlType.MenuBar" = "menu bar"; "ControlType.MenuItem" = "menu item"
    "ControlType.Menu" = "menu"; "ControlType.ProgressBar" = "progress bar"
    "ControlType.RadioButton" = "radio button"; "ControlType.ScrollBar" = "scroll bar"
    "ControlType.Slider" = "slider"; "ControlType.Spinner" = "spin button"
    "ControlType.StatusBar" = "status bar"; "ControlType.Tab" = "page tab"
    "ControlType.TabItem" = "page tab"; "ControlType.Text" = "label"
    "ControlType.TitleBar" = "title bar"; "ControlType.ToolBar" = "tool bar"
    "ControlType.ToolTip" = "tool tip"; "ControlType.Tree" = "tree"
    "ControlType.TreeItem" = "tree item"; "ControlType.Window" = "frame"
    "ControlType.Pane" = "panel"; "ControlType.Group" = "panel"
    "ControlType.Custom" = "panel"; "ControlType.Document" = "document"
    "ControlType.DataGrid" = "table"; "ControlType.DataItem" = "table cell"
    "ControlType.Header" = "table"; "ControlType.HeaderItem" = "table column"
    "ControlType.Separator" = "separator"; "ControlType.Thumb" = "indicator"
}

function Role-Of($element) {
    try {
        $type = $element.Current.ControlType
        if ($type -ne $null -and $script:ControlTypes.ContainsKey($type.ProgrammaticName)) {
            return $script:ControlTypes[$type.ProgrammaticName]
        }
        if ($type -ne $null) { return $type.ProgrammaticName }
    } catch { }
    return "unknown"
}

function Write-Node($writer, $element, $depth) {
    if ($depth -gt 40) { return }
    $name = ""; $showing = $true; $focusable = $false
    try { $name = [string]$element.Current.Name } catch { }
    try { $showing = -not $element.Current.IsOffscreen } catch { }
    try { $focusable = [bool]$element.Current.IsKeyboardFocusable } catch { }

    $writer.WriteStartElement("node")
    $writer.WriteAttributeString("role", (Role-Of $element))
    $writer.WriteAttributeString("name", $name)
    $writer.WriteAttributeString("text", "")
    $writer.WriteAttributeString("showing", $(if ($showing) { "true" } else { "false" }))
    $writer.WriteAttributeString("focusable", $(if ($focusable) { "true" } else { "false" }))
    $writer.WriteAttributeString("action", "")
    $script:Count++

    $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
    try { $child = $walker.GetFirstChild($element) } catch { $child = $null }
    while ($child -ne $null) {
        Write-Node $writer $child ($depth + 1)
        try { $child = $walker.GetNextSibling($child) } catch { $child = $null }
    }
    $writer.WriteEndElement()
}

$process = Start-Process -FilePath $Exe -PassThru
Write-Output "started $Exe as pid $($process.Id)"

$hwnd = [IntPtr]::Zero
$deadline = (Get-Date).AddSeconds($Seconds)
while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 500
    try { $process.Refresh() } catch { }
    if ($process.HasExited) {
        Write-Output "the app exited before it showed a window, exit code $($process.ExitCode)"
        exit 2
    }
    if ($process.MainWindowHandle -ne [IntPtr]::Zero) { $hwnd = $process.MainWindowHandle; break }
}

if ($hwnd -eq [IntPtr]::Zero) {
    Write-Output "no window appeared within $Seconds seconds, so there is no tree to read"
    try { Stop-Process -Id $process.Id -Force } catch { }
    exit 2
}

$script:Count = 0
$settings = New-Object System.Xml.XmlWriterSettings
$settings.Indent = $true
$writer = [System.Xml.XmlWriter]::Create((Join-Path (Get-Location) $Output), $settings)
$writer.WriteStartElement("nodes")
try {
    $window = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    Write-Node $writer $window 0
} finally {
    $writer.WriteEndElement()
    $writer.Dispose()
    try { Stop-Process -Id $process.Id -Force } catch { }
}

Write-Output "$($script:Count) nodes from 'tinyasr-dictate', written to $Output"

# A histogram, so a window that publishes everything as one role says so in one line rather than
# leaving it to be discovered in the checker's output.
[xml]$written = Get-Content $Output
$written.SelectNodes("//node") | ForEach-Object { $_.role } | Group-Object | Sort-Object Count -Descending |
    ForEach-Object { Write-Output ("  {0} {1}" -f $_.Count, $_.Name) }
