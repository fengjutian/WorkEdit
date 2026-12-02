# Is the window really blank, or is the picture of it wrong?
#
# Two pictures are taken of the same window: one is what the screen shows
# (BitBlt of the part of the screen the window is on), the other is what the
# window itself hands out (PrintWindow). If the screen shows the editor and
# the window does not, the editor is fine and the picture is wrong.

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\debug\codeweaver-editor.exe'
$sample = Join-Path $PSScriptRoot 'sample4.txt'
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
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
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

function Colours([string]$path) {
  $bitmap = New-Object System.Drawing.Bitmap $path
  $counts = @{}
  for ($y = 40; $y -lt $bitmap.Height; $y += 7) {
    for ($x = 0; $x -lt $bitmap.Width; $x += 7) {
      $p = $bitmap.GetPixel($x, $y)
      $key = "$($p.R),$($p.G),$($p.B)"
      if ($counts.ContainsKey($key)) { $counts[$key] += 1 } else { $counts[$key] = 1 }
    }
  }
  $bitmap.Dispose()
  $counts.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 3 | ForEach-Object { "$($_.Key)x$($_.Value)" }
}

$runs = 3
for ($run = 1; $run -le $runs; $run++) {
  $err = Join-Path $PSScriptRoot "s-run-$run-err.log"
  $process = Start-Process -FilePath $exe -ArgumentList @($sample) -RedirectStandardError $err -PassThru
  $handle = [IntPtr]::Zero
  for ($i = 0; $i -lt 60; $i++) {
    Start-Sleep -Milliseconds 250
    $process.Refresh()
    if (-not $process.HasExited) {
      $handle = [Win32]::Find([uint32]$process.Id)
      if ($handle -ne [IntPtr]::Zero) { break }
    }
  }
  if ($handle -eq [IntPtr]::Zero) {
    Write-Output "run $run : the window never appeared"
    Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
    continue
  }
  Start-Sleep -Seconds 4

  # What the window hands out.
  $window = New-Object Win32+RECT
  [Win32]::GetWindowRect($handle, [ref]$window) | Out-Null
  $bitmap = New-Object System.Drawing.Bitmap ($window.Right - $window.Left) ($window.Bottom - $window.Top)
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $hdc = $graphics.GetHdc()
  [Win32]::PrintWindow($handle, $hdc, 2) | Out-Null
  $graphics.ReleaseHdc($hdc)
  $bitmap.Save((Join-Path $PSScriptRoot "s-run-$run-window.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $graphics.Dispose()

  # What the screen shows, with the window in front.
  [Win32]::BringWindowToTop($handle) | Out-Null
  [Win32]::SetForegroundWindow($handle) | Out-Null
  Start-Sleep -Seconds 2
  $screen = New-Object System.Drawing.Bitmap ($window.Right - $window.Left) ($window.Bottom - $window.Top)
  $sgraphics = [System.Drawing.Graphics]::FromImage($screen)
  $shdc = $sgraphics.GetHdc()
  $sgraphics.CopyFromScreen($window.Left, $window.Top, 0, 0, $screen.Size)
  $sgraphics.ReleaseHdc($shdc)
  $screen.Save((Join-Path $PSScriptRoot "s-run-$run-screen.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $sgraphics.Dispose()

  Write-Output "run $run window: $((Colours (Join-Path $PSScriptRoot "s-run-$run-window.png")) -join '  ')"
  Write-Output "run $run screen: $((Colours (Join-Path $PSScriptRoot "s-run-$run-screen.png")) -join '  ')"
  Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 800
}
