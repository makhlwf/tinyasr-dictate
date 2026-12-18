# Pictures of the running window, at the size it opens and maximised.
#
# The design argument is not settled by reading code: it is settled by looking at the window.
#
# The first attempt captured the window's own rectangle, and both ways of doing that failed for the
# same reason: the window opens 880 by 780, the runner's screen is smaller than that, so part of the
# window sat off-screen and the capture was a black rectangle with a slice of the app in it.
# PrintWindow, which asks the window to draw itself, came back black for every child control.
#
# So this moves the window to the top left corner at a size that fits the screen, brings it to the
# front, and photographs the screen. What the screen shows is what a person would see, which is the
# only thing worth arguing about.
#
# Usage: shots_windows.ps1 -Exe path\to\tinyasr-dictate.exe -Prefix window-dark [-Seconds 90]

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Prefix,
    [int]$Seconds = 90
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public class WindowShot {
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left; public int Top; public int Right; public int Bottom; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT rect);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hWnd, IntPtr hdc, uint flags);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hWnd, int command);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hWnd, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@

[WindowShot]::SetProcessDPIAware() | Out-Null

$screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
Write-Output "screen: $($screen.Width) x $($screen.Height) at $($screen.X),$($screen.Y)"

# The whole screen, so the picture cannot be a slice of the window taken from the wrong corner.
function Capture-Screen($path) {
    $bounds = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
    $bitmap = New-Object System.Drawing.Bitmap $bounds.Width, $bounds.Height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $graphics.CopyFromScreen($bounds.X, $bounds.Y, 0, 0, (New-Object System.Drawing.Size $bounds.Width, $bounds.Height))
    $graphics.Dispose()
    $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    Write-Output "captured $path ($($bounds.Width) x $($bounds.Height))"
}

function Window-Rect($hwnd) {
    $rect = New-Object WindowShot+RECT
    [WindowShot]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
    return "$($rect.Left),$($rect.Top) to $($rect.Right),$($rect.Bottom)"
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
    Write-Output "no window appeared within $Seconds seconds"
    try { Stop-Process -Id $process.Id -Force } catch { }
    exit 2
}

try {
    # Fit it on the screen first: a window taller than the display cannot be photographed whole.
    $width = [Math]::Min(900, $screen.Width - 20)
    $height = [Math]::Min(700, $screen.Height - 60)
    [WindowShot]::SetWindowPos($hwnd, [IntPtr]::Zero, 0, 0, $width, $height, 0x0040) | Out-Null
    [WindowShot]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Seconds 3
    Write-Output "window at $width x $height, rect $(Window-Rect $hwnd)"
    Capture-Screen "$Prefix-default.png"

    [WindowShot]::ShowWindow($hwnd, 3) | Out-Null
    Start-Sleep -Seconds 3
    Write-Output "maximised, rect $(Window-Rect $hwnd)"
    Capture-Screen "$Prefix-max.png"
} finally {
    try { Stop-Process -Id $process.Id -Force } catch { }
    Start-Sleep -Seconds 1
}

exit 0
