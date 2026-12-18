# The window's accessibility tree, the way NVDA reads it.
#
# The phone has uiautomator and Linux has AT-SPI; on Windows a screen reader reads a plain Win32
# control through MSAA - IAccessible - and that is what NVDA is handed for a wxWidgets window.
#
# UI Automation was tried first and cannot answer the question: it reaches these controls through
# its legacy bridge, and the bridge reported Pane as the control type for all 27 nodes, including
# the buttons. A dump that says a window full of buttons has no buttons is a broken instrument. So
# this walks MSAA directly: role, name, state and default action per node, which is the data a
# screen reader actually speaks. The UI Automation tree is still written beside it as a second file,
# because a disagreement between the two is worth knowing about.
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
Add-Type -AssemblyName Accessibility

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class Msaa {
    [DllImport("oleacc.dll")]
    public static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint id, ref Guid iid,
        [In, Out, MarshalAs(UnmanagedType.IUnknown)] ref object ppvObject);
}
"@ -ReferencedAssemblies "Accessibility"

# The MSAA role numbers, in the words the Linux dump uses, so one checker reads both.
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

# MSAA state bits: "you can tab to this", and the two ways of being invisible.
$STATE_SYSTEM_FOCUSABLE = 0x00100000
$STATE_SYSTEM_INVISIBLE = 0x00008000
$STATE_SYSTEM_OFFSCREEN = 0x00010000

function Start-The-App {
    $process = Start-Process -FilePath $Exe -PassThru
    Write-Output "started $Exe as pid $($process.Id)"
    $deadline = (Get-Date).AddSeconds($Seconds)
    while ((Get-Date) -lt $deadline) {
        Start-Sleep -Milliseconds 500
        try { $process.Refresh() } catch { }
        if ($process.HasExited) {
            Write-Output "the app exited before it showed a window, exit code $($process.ExitCode)"
            exit 2
        }
        if ($process.MainWindowHandle -ne [IntPtr]::Zero) { return $process }
    }
    Write-Output "no window appeared within $Seconds seconds, so there is no tree to read"
    try { Stop-Process -Id $process.Id -Force } catch { }
    exit 2
}

function Msaa-Root($hwnd) {
    $iid = [Guid]"618736E0-3C3D-11CF-810C-00AA00389B71"   # IID_IAccessible
    $pointer = $null
    $hr = [Msaa]::AccessibleObjectFromWindow($hwnd, 4294967292, [ref]$iid, [ref]$pointer)  # OBJID_CLIENT
    if ($hr -ne 0 -or $pointer -eq $null) {
        Write-Output "MSAA refused the window: AccessibleObjectFromWindow returned $hr"
        return $null
    }
    # No cast to [Accessibility.IAccessible]: the object oleacc hands back is a __ComObject
    # transparent proxy, and PowerShell refuses that cast with "Cannot convert the System.__ComObject
    # value". IAccessible is IDispatch-based, so late binding calls accRole, accName and accChild on
    # it exactly as the cast would have.
    return $pointer
}

function Msaa-Write($acc, $childId, $depth) {
    if ($depth -gt 40) { return }
    $script:Count++
    $role = 0
    $name = ""
    $action = ""
    $state = 0
    try { $role = [int]$acc.accRole($childId) } catch { }
    try { $name = [string]$acc.accName($childId) } catch { }
    try { $action = [string]$acc.accDefaultAction($childId) } catch { }
    try { $state = [int]$acc.accState($childId) } catch { }
    $roleName = if ($script:Roles.ContainsKey($role)) { $script:Roles[$role] } elseif ($role -ne 0) { "role $role" } else { "unknown" }

    $script:Writer.WriteStartElement("node")
    $script:Writer.WriteAttributeString("role", $roleName)
    $script:Writer.WriteAttributeString("name", $name)
    $script:Writer.WriteAttributeString("text", "")
    $hidden = (($state -band $STATE_SYSTEM_INVISIBLE) -ne 0) -or (($state -band $STATE_SYSTEM_OFFSCREEN) -ne 0)
    $script:Writer.WriteAttributeString("showing", $(if ($hidden) { "false" } else { "true" }))
    $script:Writer.WriteAttributeString("focusable", $(if (($state -band $STATE_SYSTEM_FOCUSABLE) -ne 0) { "true" } else { "false" }))
    $script:Writer.WriteAttributeString("action", $action)

    # Only the object itself has children to enumerate; a simple child is a leaf by definition.
    if ($childId -eq 0) {
        $count = 0
        try { $count = [int]$acc.accChildCount } catch { }
        for ($index = 1; $index -le $count; $index++) {
            $child = $null
            try { $child = $acc.accChild($index) } catch { continue }
            if ($child -eq $null) { continue }
            # A child is either a simple child id - a number - or an object with its own tree.
            # The number test is the reliable one here, for the same reason as above.
            if ($child -is [int] -or $child -is [long] -or $child -is [double] -or $child -is [string]) {
                Msaa-Write $acc ([int]$child) ($depth + 1)
            } else {
                Msaa-Write $child 0 ($depth + 1)
            }
        }
    }
    $script:Writer.WriteEndElement()
}

# UI Automation, written beside the MSAA tree: it is the other half of what Windows publishes, and
# the two disagreeing is information.
$script:ControlTypes = @{
    "ControlType.Button" = "push button"; "ControlType.CheckBox" = "check box"
    "ControlType.ComboBox" = "combo box"; "ControlType.Edit" = "entry"
    "ControlType.Hyperlink" = "link"; "ControlType.List" = "list"
    "ControlType.ListItem" = "list item"; "ControlType.MenuBar" = "menu bar"
    "ControlType.MenuItem" = "menu item"; "ControlType.ProgressBar" = "progress bar"
    "ControlType.RadioButton" = "radio button"; "ControlType.Slider" = "slider"
    "ControlType.StatusBar" = "status bar"; "ControlType.Tab" = "page tab"
    "ControlType.TabItem" = "page tab"; "ControlType.Text" = "label"
    "ControlType.ToolBar" = "tool bar"; "ControlType.Tree" = "tree"
    "ControlType.TreeItem" = "tree item"; "ControlType.Window" = "frame"
    "ControlType.Pane" = "panel"; "ControlType.Group" = "panel"
    "ControlType.Custom" = "panel"; "ControlType.Document" = "document"
    "ControlType.DataGrid" = "table"; "ControlType.DataItem" = "table cell"
}

function Uia-Write($element, $depth) {
    if ($depth -gt 40) { return }
    $script:UiaCount++
    $role = "unknown"
    try {
        $type = $element.Current.ControlType
        if ($type -ne $null -and $script:ControlTypes.ContainsKey($type.ProgrammaticName)) {
            $role = $script:ControlTypes[$type.ProgrammaticName]
        } elseif ($type -ne $null) {
            $role = $type.ProgrammaticName
        }
    } catch { }
    $name = ""
    try { $name = [string]$element.Current.Name } catch { }
    $focusable = $false
    $showing = $false
    try { $focusable = [bool]$element.Current.IsKeyboardFocusable } catch { }
    try { $showing = -not [bool]$element.Current.IsOffscreen } catch { }
    $script:UiaWriter.WriteStartElement("node")
    $script:UiaWriter.WriteAttributeString("role", $role)
    $script:UiaWriter.WriteAttributeString("name", $name)
    $script:UiaWriter.WriteAttributeString("text", "")
    $script:UiaWriter.WriteAttributeString("showing", $(if ($showing) { "true" } else { "false" }))
    $script:UiaWriter.WriteAttributeString("focusable", $(if ($focusable) { "true" } else { "false" }))
    $script:UiaWriter.WriteAttributeString("action", "")
    try {
        $walker = [System.Windows.Automation.TreeWalker]::ControlViewWalker
        $child = $walker.GetFirstChild($element)
        while ($child -ne $null) {
            Uia-Write $child ($depth + 1)
            $child = $walker.GetNextSibling($child)
        }
    } catch { }
    $script:UiaWriter.WriteEndElement()
}

$process = Start-The-App
$hwnd = $process.MainWindowHandle

try {
    $root = Msaa-Root $hwnd
    if ($root -ne $null) {
        $script:Writer = [System.Xml.XmlWriter]::Create($Output)
        $script:Count = 0
        $script:Writer.WriteStartDocument()
        $script:Writer.WriteStartElement("tree")
        $script:Writer.WriteAttributeString("application", "tinyasr-dictate")
        $script:Writer.WriteAttributeString("source", "MSAA")
        Msaa-Write $root 0 0
        $script:Writer.WriteEndElement()
        $script:Writer.WriteEndDocument()
        $script:Writer.Flush()
        $script:Writer.Close()
        Write-Output "$($script:Count) nodes written to $Output from MSAA, which is what NVDA reads"
    } else {
        Write-Output "no MSAA tree, so the UI Automation tree below is all there is"
    }

    $uiaRoot = [System.Windows.Automation.AutomationElement]::FromHandle($hwnd)
    if ($uiaRoot -ne $null) {
        $script:UiaWriter = [System.Xml.XmlWriter]::Create("$Output.uia.xml")
        $script:UiaCount = 0
        $script:UiaWriter.WriteStartDocument()
        $script:UiaWriter.WriteStartElement("tree")
        $script:UiaWriter.WriteAttributeString("application", "tinyasr-dictate")
        $script:UiaWriter.WriteAttributeString("source", "UI Automation")
        Uia-Write $uiaRoot 0
        $script:UiaWriter.WriteEndElement()
        $script:UiaWriter.WriteEndDocument()
        $script:UiaWriter.Flush()
        $script:UiaWriter.Close()
        Write-Output "$($script:UiaCount) nodes written to $Output.uia.xml from UI Automation"
    }
} finally {
    try { Stop-Process -Id $process.Id -Force } catch { }
    Start-Sleep -Seconds 2
}

exit 0
