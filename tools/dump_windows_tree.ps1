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

# The MSAA role numbers, in the words the Linux dump uses, so one checker reads both.
#
# wxWidgets controls are plain Win32 controls, and what NVDA reads from them is MSAA, not UI
# Automation: UIA reaches them through the legacy bridge, whose ControlType for every one of them
# comes back as Pane. The first dump of this window was 27 nodes and all 27 were panes, which would
# have said "the window publishes no buttons" about a window full of buttons. LegacyIAccessible is
# the bridge's own answer, and its Role is the number a screen reader actually gets.
$script:Roles = @{
    0x1  = "title bar"
    0x2  = "menu bar"
    0x3  = "scroll bar"
    0x8  = "alert"
    0x9  = "frame"
    0xA  = "panel"
    0xB  = "menu"
    0xC  = "menu item"
    0xD  = "tool tip"
    0xF  = "document"
    0x10 = "panel"
    0x14 = "panel"
    0x16 = "tool bar"
    0x17 = "status bar"
    0x1D = "table cell"
    0x1E = "link"
    0x21 = "list"
    0x22 = "list item"
    0x23 = "tree"
    0x24 = "table"
    0x25 = "page tab"
    0x29 = "label"
    0x2A = "entry"
    0x2B = "push button"
    0x2C = "check box"
    0x2D = "radio button"
    0x2E = "combo box"
    0x30 = "progress bar"
    0x33 = "slider"
    0x3C = "page tab"
}

# UI Automation's own control types, for the controls that do have a native UIA provider.
$script:ControlTypes = @{
    "ControlType.Button"      = "push button"
    "ControlType.CheckBox"    = "check box"
    "ControlType.ComboBox"    = "combo box"
    "ControlType.Edit"        = "entry"
    "ControlType.Hyperlink"   = "link"
    "ControlType.List"        = "list"
    "ControlType.ListItem"    = "list item"
    "ControlType.MenuBar"     = "menu bar"
    "ControlType.MenuItem"    = "menu item"
    "ControlType.ProgressBar" = "progress bar"
    "ControlType.RadioButton" = "radio button"
    "ControlType.Slider"      = "slider"
    "ControlType.StatusBar"   = "status bar"
    "ControlType.Tab"         = "page tab"
    "ControlType.TabItem"     = "page tab"
    "ControlType.Text"        = "label"
    "ControlType.ToolBar"     = "tool bar"
    "ControlType.Tree"        = "tree"
    "ControlType.TreeItem"    = "tree item"
    "ControlType.Window"      = "frame"
    "ControlType.Pane"        = "panel"
    "ControlType.Group"       = "panel"
    "ControlType.Custom"      = "panel"
    "ControlType.Document"    = "document"
    "ControlType.DataGrid"    = "table"
    "ControlType.DataItem"    = "table cell"
}

# MSAA state bits, which is how the legacy bridge says "you can tab to this" and "it is on screen".
$STATE_SYSTEM_FOCUSABLE = 0x00100000
$STATE_SYSTEM_INVISIBLE = 0x00008000
$STATE_SYSTEM_OFFSCREEN = 0x00010000

function Legacy-Of($element) {
    try {
        return $element.GetCurrentPattern([System.Windows.Automation.LegacyIAccessiblePattern]::Pattern)
    } catch {
        return $null
    }
}

function Role-Of($element) {
    $legacy = Legacy-Of $element
    if ($legacy -ne $null) {
        $role = 0
        try { $role = [int]$legacy.Current.Role } catch { }
        if ($role -ne 0 -and $script:Roles.ContainsKey($role)) {
            $script:LegacyRoles++
            return $script:Roles[$role]
        }
        if ($role -ne 0) {
            $script:LegacyRoles++
            return "role $role"
        }
    }
    try {
        $type = $element.Current.ControlType
        if ($type -ne $null -and $script:ControlTypes.ContainsKey($type.ProgrammaticName)) {
            return $script:ControlTypes[$type.ProgrammaticName]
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
    $legacy = Legacy-Of $element
    if ($legacy -ne $null) {
        try {
            $name = [string]$legacy.Current.Name
            if ($name) { return $name }
        } catch { }
    }
    try { return [string]$element.Current.Name } catch { return "" }
}

function Action-Of($element) {
    $legacy = Legacy-Of $element
    if ($legacy -ne $null) {
        try { return [string]$legacy.Current.DefaultAction } catch { }
    }
    return ""
}

function Flag-Of($element, $which) {
    $legacy = Legacy-Of $element
    if ($legacy -ne $null) {
        try {
            $state = [int]$legacy.Current.State
            if ($which -eq "focusable") { return (($state -band $STATE_SYSTEM_FOCUSABLE) -ne 0) }
            $hidden = (($state -band $STATE_SYSTEM_INVISIBLE) -ne 0) -or (($state -band $STATE_SYSTEM_OFFSCREEN) -ne 0)
            return (-not $hidden)
        } catch { }
    }
    try {
        if ($which -eq "focusable") { return [bool]$element.Current.IsKeyboardFocusable }
        return -not [bool]$element.Current.IsOffscreen
    } catch { return $false }
}

$script:Writer = [System.Xml.XmlWriter]::Create($Output)
$script:Count = 0
# How many nodes got their role from the legacy bridge. If this is zero, the dump has names but no
# roles, and "no focus stop is silent" was not really checked.
$script:LegacyRoles = 0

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
    $script:Writer.WriteAttributeString("action", (Action-Of $element))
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
    Write-Output "$($script:Count) nodes written to $Output, $($script:LegacyRoles) of them with a role from the legacy bridge"
} finally {
    try { Stop-Process -Id $process.Id -Force } catch { }
    Start-Sleep -Seconds 2
}

exit 0
