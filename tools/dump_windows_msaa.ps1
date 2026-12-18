# The window's accessibility tree through MSAA - IAccessible - which is what NVDA reads on Windows.
#
# Three earlier attempts at this died in PowerShell: a signed id that would not convert to unsigned,
# then a __ComObject that PowerShell refused to cast to Accessibility.IAccessible. The lesson was not
# to give up on MSAA, it was to stop doing COM from a scripting language. This is C#, compiled by
# Add-Type, where the interop is typed: AccessibleObjectFromWindow fills an IntPtr and
# Marshal.GetTypedObjectForIUnknown turns it into an IAccessible, which is the pattern that works.
#
# Roles are the MSAA constants, written in the same words the Linux AT-SPI dump uses, so one checker
# reads both trees and a Windows control that says "panel" says it in the same language as a GTK one.
#
# Usage: dump_windows_msaa.ps1 -Exe path\to\tinyasr-dictate.exe -Output tree-msaa.xml [-Seconds 90]

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Output,
    [int]$Seconds = 90
)

$ErrorActionPreference = "Stop"

Add-Type -ReferencedAssemblies "Accessibility", "System.Xml" -TypeDefinition @"
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Xml;
using Accessibility;

public class MsaaDump
{
    [DllImport("oleacc.dll")]
    private static extern int AccessibleObjectFromWindow(IntPtr hwnd, uint id, ref Guid iid, out IntPtr ppv);

    private static readonly Guid IID_IAccessible = new Guid("618736E0-3C3D-11CF-810C-00AA00389B71");

    private static readonly Dictionary<int, string> Roles = new Dictionary<int, string>
    {
        { 0x01, "title bar" }, { 0x02, "menu bar" }, { 0x03, "scroll bar" }, { 0x08, "alert" },
        { 0x09, "frame" }, { 0x0A, "panel" }, { 0x0B, "menu" }, { 0x0C, "menu item" },
        { 0x0D, "tool tip" }, { 0x0F, "document" }, { 0x10, "panel" }, { 0x12, "dialog" },
        { 0x14, "panel" }, { 0x15, "separator" }, { 0x16, "tool bar" }, { 0x17, "status bar" },
        { 0x18, "table" }, { 0x19, "table column" }, { 0x1A, "table column" }, { 0x1D, "table cell" },
        { 0x1E, "link" }, { 0x21, "list" }, { 0x22, "list item" }, { 0x23, "tree" },
        { 0x24, "tree item" }, { 0x25, "page tab" }, { 0x27, "indicator" }, { 0x28, "graphic" },
        { 0x29, "label" }, { 0x2A, "text" }, { 0x2B, "push button" }, { 0x2C, "check box" },
        { 0x2D, "radio button" }, { 0x2E, "combo box" }, { 0x2F, "combo box" },
        { 0x30, "progress bar" }, { 0x32, "entry" }, { 0x33, "slider" }, { 0x34, "spin button" },
        { 0x3C, "page tab" }, { 0x3E, "push button" }, { 0x40, "push button" },
    };

    private const int STATE_SYSTEM_INVISIBLE = 0x00008000;
    private const int STATE_SYSTEM_OFFSCREEN = 0x00010000;
    private const int STATE_SYSTEM_FOCUSABLE = 0x00100000;

    private static int count;

    public static int Count { get { return count; } }

    private static IAccessible FromWindow(IntPtr hwnd)
    {
        IntPtr pointer = IntPtr.Zero;
        Guid iid = IID_IAccessible;
        int hr = AccessibleObjectFromWindow(hwnd, 0xFFFFFFFCu, ref iid, out pointer);
        if (hr != 0 || pointer == IntPtr.Zero) { return null; }
        return (IAccessible)Marshal.GetTypedObjectForIUnknown(pointer, typeof(IAccessible));
    }

    private static int RoleOf(IAccessible acc, object child)
    {
        try
        {
            object value = acc.get_accRole(child);
            if (value is int) { return (int)value; }
            if (value != null) { return Convert.ToInt32(value); }
        }
        catch { }
        return 0;
    }

    private static string NameOf(IAccessible acc, object child)
    {
        try { return acc.get_accName(child) ?? ""; } catch { return ""; }
    }

    private static int StateOf(IAccessible acc, object child)
    {
        try
        {
            object value = acc.get_accState(child);
            if (value is int) { return (int)value; }
            if (value != null) { return Convert.ToInt32(value); }
        }
        catch { }
        return 0;
    }

    private static string ActionOf(IAccessible acc, object child)
    {
        try { return acc.get_accDefaultAction(child) ?? ""; } catch { return ""; }
    }

    private static void Walk(IAccessible acc, object child, int depth, XmlWriter writer)
    {
        if (depth > 40) { return; }
        int role = RoleOf(acc, child);
        int state = StateOf(acc, child);
        bool showing = (state & (STATE_SYSTEM_INVISIBLE | STATE_SYSTEM_OFFSCREEN)) == 0;
        bool focusable = (state & STATE_SYSTEM_FOCUSABLE) != 0;

        writer.WriteStartElement("node");
        writer.WriteAttributeString("role", Roles.ContainsKey(role) ? Roles[role] : ("role " + role));
        writer.WriteAttributeString("name", NameOf(acc, child));
        writer.WriteAttributeString("text", "");
        writer.WriteAttributeString("showing", showing ? "true" : "false");
        writer.WriteAttributeString("focusable", focusable ? "true" : "false");
        writer.WriteAttributeString("action", ActionOf(acc, child));
        count++;

        if (child is int && (int)child != 0)
        {
            // A simple child has no children of its own.
            writer.WriteEndElement();
            return;
        }

        int children = 0;
        try { children = acc.accChildCount; } catch { }
        for (int index = 1; index <= children; index++)
        {
            object next = null;
            try { next = acc.get_accChild(index); } catch { }
            if (next == null)
            {
                Walk(acc, index, depth + 1, writer);
            }
            else if (next is IAccessible)
            {
                Walk((IAccessible)next, 0, depth + 1, writer);
            }
        }
        writer.WriteEndElement();
    }

    public static int Dump(IntPtr hwnd, string path)
    {
        count = 0;
        IAccessible root = FromWindow(hwnd);
        if (root == null) { return -1; }
        XmlWriterSettings settings = new XmlWriterSettings();
        settings.Indent = true;
        using (XmlWriter writer = XmlWriter.Create(path, settings))
        {
            writer.WriteStartElement("nodes");
            Walk(root, 0, 0, writer);
            writer.WriteEndElement();
        }
        return count;
    }
}
"@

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

try {
    $path = Join-Path (Get-Location) $Output
    $nodes = [MsaaDump]::Dump($hwnd, $path)
    if ($nodes -lt 0) {
        Write-Output "MSAA refused the window: AccessibleObjectFromWindow returned no object"
        exit 3
    }
    Write-Output "$nodes nodes from 'tinyasr-dictate', written to $Output"
    [xml]$written = Get-Content $path
    $written.SelectNodes("//node") | ForEach-Object { $_.role } | Group-Object |
        Sort-Object Count -Descending | ForEach-Object { Write-Output ("  {0} {1}" -f $_.Count, $_.Name) }
} finally {
    try { Stop-Process -Id $process.Id -Force } catch { }
}

exit 0
