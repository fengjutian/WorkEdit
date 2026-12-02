# Is the blank window the editor's fault, or the machine's?
#
# The editor is started the way a person starts it. Its window is looked at
# twice: once as it is, and once after it has been brought to the front. A
# window that is behind other windows is not presented by the system, so a
# window that was never in front can look empty even though the editor is
# drawing in it.

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\debug\codeweaver-editor.exe'
$sample = Join-Path $PSScriptRoot 'sample6.txt'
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
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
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
      if (!text.ToString().EndsWith("CodeWeaver")) return true;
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

function Look([IntPtr]$handle, [string]$path) {
  $window = New-Object Win32+RECT
  [Win32]::GetWindowRect($handle, [ref]$window) | Out-Null
  $width = $window.Right - $window.Left
  $height = $window.Bottom - $window.Top
  $bitmap = New-Object System.Drawing.Bitmap $width, $height
  $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
  $hdc = $graphics.GetHdc()
  [Win32]::PrintWindow($handle, $hdc, 2) | Out-Null
  $graphics.ReleaseHdc($hdc)
  $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
  $counts = @{}
  for ($y = 40; $y -lt $height; $y += 9) {
    for ($x = 0; $x -lt $width; $x += 9) {
      $p = $bitmap.GetPixel($x, $y)
      $key = "$($p.R),$($p.G),$($p.B)"
      if ($counts.ContainsKey($key)) { $counts[$key] += 1 } else { $counts[$key] = 1 }
    }
  }
  $bitmap.Dispose()
  $counts.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 2 | ForEach-Object { "$($_.Key)x$($_.Value)" }
}

$runs = 4
for ($run = 1; $run -le $runs; $run++) {
  $err = Join-Path $PSScriptRoot "f-run-$run-err.log"
  $process = Start-Process -FilePath $exe -ArgumentList @($sample) -RedirectStandardError $err -PassThru
  $handle = [IntPtr]::Zero
  for ($i = 0; $i -lt 80; $i++) {
    Start-Sleep -Milliseconds 100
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
  $before = Look $handle (Join-Path $PSScriptRoot "f-run-$run-before.png")
  [Win32]::BringWindowToTop($handle) | Out-Null
  [Win32]::SetForegroundWindow($handle) | Out-Null
  Start-Sleep -Seconds 2
  $after = Look $handle (Join-Path $PSScriptRoot "f-run-$run-after.png")
  Write-Output "run $run as it was : $($before -join '  ')"
  Write-Output "run $run in front  : $($after -join '  ')"
  Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 800
}
