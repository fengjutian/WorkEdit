# What does the editor say when its window stays blank?
#
# The editor is started the way a person starts it. Its own words are kept:
# stderr, stdout and the log of the development mode.

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\debug\codeweaver-editor.exe'
$sample = Join-Path $PSScriptRoot 'sample2.txt'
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
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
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

function Save-Shot([IntPtr]$handle, [string]$path) {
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
  $graphics.Dispose()
  # What colours are in the picture?
  $again = New-Object System.Drawing.Bitmap $path
  $counts = @{}
  for ($y = 40; $y -lt $height; $y += 7) {
    for ($x = 0; $x -lt $width; $x += 7) {
      $p = $again.GetPixel($x, $y)
      $key = "$($p.R),$($p.G),$($p.B)"
      if ($counts.ContainsKey($key)) { $counts[$key] += 1 } else { $counts[$key] = 1 }
    }
  }
  $again.Dispose()
  $top = $counts.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 5
  foreach ($entry in $top) { Write-Output "  colour $($entry.Key) x$($entry.Value)" }
}

$err = Join-Path $PSScriptRoot 'app-err.log'
$out = Join-Path $PSScriptRoot 'app-out.log'
$process = Start-Process -FilePath $exe -ArgumentList @($sample, '--dev') `
  -RedirectStandardOutput $out -RedirectStandardError $err -PassThru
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

Start-Sleep -Seconds 4
Write-Output '--- the window as it is after four seconds ---'
Save-Shot $handle (Join-Path $PSScriptRoot 'before-resize.png')

Write-Output '--- what the editor says ---'
if (Test-Path $err) { Get-Content $err | Select-Object -First 30 }
if (Test-Path $out) { Get-Content $out | Select-Object -First 30 }
$devLog = Join-Path $root '.dev-logs\editor.log'
if (Test-Path $devLog) { Write-Output '--- dev log ---'; Get-Content $devLog }

# One pixel more, to make the window tell the editor that it has a new size.
$window = New-Object Win32+RECT
[Win32]::GetWindowRect($handle, [ref]$window) | Out-Null
$flags = 0x0004
[Win32]::SetWindowPos($handle, [IntPtr]::Zero, $window.Left, $window.Top,
  ($window.Right - $window.Left) + 1, ($window.Bottom - $window.Top) + 1, $flags) | Out-Null
Start-Sleep -Seconds 3
Write-Output '--- the window after it was told that it has a new size ---'
Save-Shot $handle (Join-Path $PSScriptRoot 'after-resize.png')

Write-Output '--- what the editor says now ---'
if (Test-Path $err) { Get-Content $err | Select-Object -First 30 }

Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
