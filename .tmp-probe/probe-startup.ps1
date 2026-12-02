# Capture what the editor's window looks like right after it starts.
# Nothing here moves the mouse, resizes the window or brings it to the front
# on purpose: the editor is started the way a person starts it, and the
# picture is taken of its own window.

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\debug\codeweaver-editor.exe'
$out = Join-Path $PSScriptRoot 'startup.png'
$sample = Join-Path $PSScriptRoot 'sample.txt'
Set-Content -Path $sample -Value "fn main() {}" -Encoding UTF8

$sig = @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class Win32 {
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc callback, IntPtr extra);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder text, int max);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);

  public delegate bool EnumProc(IntPtr h, IntPtr extra);
  public struct RECT { public int Left, Top, Right, Bottom; }
  public struct POINT { public int X, Y; }

  public static IntPtr Find(uint wanted) {
    IntPtr found = IntPtr.Zero;
    EnumWindows(delegate(IntPtr h, IntPtr extra) {
      uint pid;
      GetWindowThreadProcessId(h, out pid);
      if (pid != wanted) return true;
      if (!IsWindowVisible(h)) return true;
      var text = new StringBuilder(256);
      GetWindowText(h, text, 256);
      if (text.ToString() != "CodeWeaver") return true;
      RECT r;
      if (!GetClientRect(h, out r) || r.Right <= 0 || r.Bottom <= 0) return true;
      found = h;
      return false;
    }, IntPtr.Zero);
    return found;
  }
}
'@
Add-Type -TypeDefinition $sig
Add-Type -AssemblyName System.Drawing
[Win32]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null

$process = Start-Process -FilePath $exe -ArgumentList @($sample) -PassThru
$handle = [IntPtr]::Zero
for ($i = 0; $i -lt 60; $i++) {
  Start-Sleep -Milliseconds 250
  $process.Refresh()
  if (-not $process.HasExited) {
    $handle = [Win32]::Find([uint32]$process.Id)
    if ($handle -ne [IntPtr]::Zero) { break }
  }
}
if ($handle -eq [IntPtr]::Zero) { throw 'the editor window never appeared' }
Write-Output "window: $handle dpi: $([Win32]::GetDpiForWindow($handle))"

$client = New-Object Win32+RECT
[Win32]::GetClientRect($handle, [ref]$client) | Out-Null
$window = New-Object Win32+RECT
[Win32]::GetWindowRect($handle, [ref]$window) | Out-Null
Write-Output "client: $($client.Right)x$($client.Bottom)  window: $($window.Right - $window.Left)x$($window.Bottom - $window.Top)"

# The first frame needs the GPU and the fonts.
Start-Sleep -Seconds 4

[Win32]::GetClientRect($handle, [ref]$client) | Out-Null
[Win32]::GetWindowRect($handle, [ref]$window) | Out-Null
Write-Output "after 4s client: $($client.Right)x$($client.Bottom)  window: $($window.Right - $window.Left)x$($window.Bottom - $window.Top)"

$width = $window.Right - $window.Left
$height = $window.Bottom - $window.Top
$bitmap = New-Object System.Drawing.Bitmap $width, $height
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$hdc = $graphics.GetHdc()
$ok = [Win32]::PrintWindow($handle, $hdc, 2)
$graphics.ReleaseHdc($hdc)
$bitmap.Save($out, [System.Drawing.Imaging.ImageFormat]::Png)
$graphics.Dispose()
Write-Output "print window: $ok"
Write-Output "saved $out"

Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
