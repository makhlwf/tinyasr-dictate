# The window's accessibility tree, the way NVDA reads it.
#
# The phone has uiautomator and Linux has AT-SPI; on Windows the tree a screen reader walks is UI
# Automation, and nothing else. This launches the app, waits for its window, walks the control view
# - the view NVDA asks for by default - and writes the same XML shape tools/check_desktop_ui.py
# already reads, with UI Automation's control types mapped to the role names that checker knows.
#
# The properties are read one by one and a failed read becomes an empty value rather than an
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

# UI Automation control types, in the words the Linux dump uses, so one checker reads both.
$script:Roles = @{
    "ControlType.Button"       = "push button"
    "ControlType.Calendar"     = "calendar"
    "ControlType.CheckBox"     = "check box"
    "ControlType.ComboBox"     = "combo box"
    "ControlType.Edit"         = "entry"
    "ControlType.Hyperlink"    = "link"
    "ControlType.Image"        = "image"
    "ControlType.ListItem"     = "list item"
    "ControlType.List"         = "list"
    "ControlType.Menu"         = "menu"
    "ControlType.MenuBar"      = "menu bar"
    "ControlType.MenuItem"     = "menu item"
    "ControlType.ProgressBar"  = "progress bar"
    "ControlType.RadioButton"  = "radio button"
    "ControlType.ScrollBar"    = "scroll bar"
    "ControlType.Slider"       = "slider"
    "ControlType.Spinner"      = "spin button"
    "ControlType.StatusBar"    = "status bar"
    "ControlType.Tab"          = "page tab"
    "ControlType.TabItem"      = "page tab"
    "ControlType.Text"         = "label"
    "ControlType.ToolBar"      = "tool bar"
    "ControlType.ToolTip"      = "tool tip"
    "ControlType.Tree"         = "tree"
    "ControlType.TreeItem"     = "tree item"
    "ControlType.Custom"       = "panel"
    "ControlType.Group"        = "panel"
    "ControlType.Pane"         = "panel"
    "ControlType.Header"       = "heading"
    "ControlType.HeaderItem"   = "heading"
    "ControlType.Separator"    = "separator"
    "ControlType.Table"        = "table"
    "ControlType.DataGrid"     = "table"
    "ControlType.DataItem"     = "table cell"
    "ControlType.Document"     = "document"
    "ControlType.Window"       = "frame"
    "ControlType.TitleBar"     = "title bar"
}

function Role-Of($element) {
    try {
        $type = $element.Current.ControlType
        if ($type -ne $null -and $script:Roles.ContainsKey($type.ProgrammaticName)) {
            return $script:Roles[$type.ProgrammaticName]
        }
        if ($type -ne $null) { return $type.ProgrammaticName }
    } catch { }
    return "unknown"
}

# What the control says. Name is what a screen reader announces; the patterns carry the text a
# control holds without putting it in its name, which is how an edit field and a grid cell behave.
function Text-Of($element) {
    try {
        $pattern = $element.GetCurrentPattern([System.Windows.Automation.TextPattern]::Pattern)
        $text = $pattern.DocumentRange.GetText(-1)
        if ($text) { return $text }
    } catch { }
    try {
        $pattern = $element.GetCurrentPattern([System.Windows.Automation.ValuePattern]::Pattern)
        if ($pattern.Current.Value) { return [string]$pattern.Current.Value }
    } catch { }
    return ""
}

function Name-Of($element) {
    try { return [string]$element.Current.Name } catch { return "" }
}

function Flag-Of($element, $which) {
    try {
        if ($which -eq "focusable") { return [bool]$element.Current.IsKeyboardFocusable }
        return -not [bool]$element.Current.IsOffscreen
    } catch { return $false }
}

$script:Writer = [System.Xml.XmlWriter]::Create($Output)
$script:Count = 0

function Write-Node($element, $depth) {
    if ($depth -gt 40) { return }
    $script:Count++
    $role = Role-Of $element
    $script:Writer.WriteStartElement("node")
    $script:Writer.WriteAttributeString("role", $role)
    $script:Writer.WriteAttributeString("name", (Name-Of $element))
    $script:Writer.WriteAttributeString("text", (Text-Of $element))
    $script:Writer.WriteAttributeString("showing", $(if (Flag-Of $element "showing") { "true" } else { "false" }))
    $script:Writer.WriteAttributeString("focusable", $(if (Flag-Of $element "focusable") { "true" } else { "false" }))
    try {
        $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
        $child = $walker.GetFirstChild($element)
        while ($child -ne $null) {
            Write-Node $child ($depth + 1)
            $child = $walker.GetNextSibling($child)
        }
    } catch { }
    $script:Writer.WriteEndElement()
}

$process = Start-Process -FilePath $Exe -PassThru
Write-Output "started $Exe as pid $($process.Id)"

$root = $null
$deadline = (Get-Date).AddSeconds($Seconds)
while ((Get-Date) -lt $deadline) {
    Start-Sleep -Milliseconds 500
    try { $process.Refresh() } catch { }
    if ($process.HasExited) {
        Write-Output "the app exited before it showed a window, exit code $($process.ExitCode)"
        exit 2
    }
    if ($process.MainWindowHandle -ne [IntPtr]::Zero) {
        $root = [System.Windows.Automation.AutomationElement]::FromHandle($process.MainWindowHandle)
        if ($root -ne $null) { break }
    }
}

if ($root -eq $null) {
    Write-Output "no window appeared within $Seconds seconds, so there is no tree to read"
    try { Stop-Process -Id $process.Id -Force } catch { }
    exit 2
}

Write-Output "window: '$($root.Current.Name)' from $($root.Current.ClassName)"
try {
    $script:Writer.WriteStartDocument()
    $script:Writer.WriteStartElement("tree")
    $script:Writer.WriteAttributeString("application", (Name-Of $root))
    Write-Node $root 0
    $script:Writer.WriteEndElement()
    $script:Writer.WriteEndDocument()
    $script:Writer.Flush()
    $script:Writer.Close()
    Write-Output "$($script:Count) nodes written to $Output"
} finally {
    try { Stop-Process -Id $process.Id -Force } catch { }
    Start-Sleep -Seconds 2
}

exit 0
