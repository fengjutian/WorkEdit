# How long is the editor's window white when it starts?
#
# The editor is started the way a person starts it, and its window is looked
# at again and again right after: the picture says whether the editor is
# there yet.

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\debug\codeweaver-editor.exe'
$sample = Join-Path $PSScriptRoot 'sample5.txt'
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
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);

  public delegate bool EnumProc(IntPtr h, IntPtr extra);
  public struct RECT { public int Left, Top, Right, Bottom; }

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

function Look([IntPtr]$handle) {
  $window = New-Object Win32+RECT
  [Win32]::GetWindowRect($handle, [ref]$window) | Out-Null
  $width = $window.Right - $window.Left
  $height = $window.Bottom - $window.Top
  $bitmap = New-Object System.Drawing.Bitmap $width, $height
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $hdc = $graphics.GetHdc()
  [Win32]::PrintWindow($handle, $hdc, 2) | Out-Null
  $graphics.ReleaseHdc($hdc)
  $counts = @{}
  for ($y = 40; $y -lt $height; $y += 9) {
    for ($x = 0; $x -lt $width; $x += 9) {
      $p = $bitmap.GetPixel($x, $y)
      $key = "$($p.R),$($p.G),$($p.B)"
      if ($counts.ContainsKey($key)) { $counts[$key] += 1 } else { $counts[$key] = 1 }
    }
  }
  $bitmap.Dispose()
  $top = $counts.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 1
  "$($top.Key) x$($top.Value)"
}

$process = Start-Process -FilePath $exe -ArgumentList @($sample) -PassThru
$handle = [IntPtr]::Zero
$watch = [System.Diagnostics.Stopwatch]::StartNew()
for ($i = 0; $i -lt 120; $i++) {
  Start-Sleep -Milliseconds 50
  $process.Refresh()
  if (-not $process.HasExited) {
    $handle = [Win32]::Find([uint32]$process.Id)
    if ($handle -ne [IntPtr]::Zero) { break }
  }
}
Write-Output "the window appeared after $([int]$watch.ElapsedMilliseconds) ms"

foreach ($moment in 0, 100, 200, 400, 700, 1200, 2000, 3500) {
  $watch.Restart()
  Start-Sleep -Milliseconds $moment
  Write-Output ("{0,5} ms : {1}" -f $watch.ElapsedMilliseconds, (Look $handle))
}
Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
