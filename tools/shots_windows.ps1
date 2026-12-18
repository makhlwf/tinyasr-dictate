# Pictures of the running window, at the size it opens and maximised.
#
# The design argument is not settled by reading code: it is settled by looking at the window. This
# launches the app, waits for its window, captures it with PrintWindow (which asks the window to
# draw itself, so a covered or unfocused window still comes out right), maximises it and captures
# it again. A second capture of the same rectangle straight off the screen is written beside each
# one: PrintWindow can come back blank for a window that has not painted yet, and a blank picture
# must not be mistaken for a dark one.
#
# The theme comes from the system, so the caller sets it before launching: the app follows the
# system appearance and does not switch it itself.
#
# Usage: shots_windows.ps1 -Exe path\to\tinyasr-dictate.exe -Prefix window-dark [-Seconds 90]

param(
    [Parameter(Mandatory = $true)][string]$Exe,
    [Parameter(Mandatory = $true)][string]$Prefix,
    [int]$Seconds = 90
)

$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing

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
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@

[WindowShot]::SetProcessDPIAware() | Out-Null

function Capture($hwnd, $path, $fromScreen) {
    $rect = New-Object WindowShot+RECT
    [WindowShot]::GetWindowRect($hwnd, [ref]$rect) | Out-Null
    $width = $rect.Right - $rect.Left
    $height = $rect.Bottom - $rect.Top
    if ($width -le 0 -or $height -le 0) { throw "the window has no size to capture" }
    $bitmap = New-Object System.Drawing.Bitmap $width, $height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    if ($fromScreen) {
        $graphics.CopyFromScreen($rect.Left, $rect.Top, 0, 0, (New-Object System.Drawing.Size $width, $height))
    } else {
        $hdc = $graphics.GetHdc()
        [WindowShot]::PrintWindow($hwnd, $hdc, 2) | Out-Null
        $graphics.ReleaseHdc($hdc)
    }
    $graphics.Dispose()
    $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bitmap.Dispose()
    Write-Output "captured $path ($width x $height)"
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
    [WindowShot]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Seconds 3
    Capture $hwnd "$Prefix-default.png" $false
    Capture $hwnd "$Prefix-default-screen.png" $true

    [WindowShot]::ShowWindow($hwnd, 3) | Out-Null
    Start-Sleep -Seconds 3
    Capture $hwnd "$Prefix-max.png" $false
    Capture $hwnd "$Prefix-max-screen.png" $true
} finally {
    try { Stop-Process -Id $process.Id -Force } catch { }
    Start-Sleep -Seconds 1
}

exit 0
