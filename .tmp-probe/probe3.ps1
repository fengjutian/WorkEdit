# How often does the editor's window stay blank when it starts?
#
# The editor is started the way a person starts it, and the picture of its
# own window is taken four seconds later. Nothing here moves the mouse or
# resizes the window: the check is about the window as it appears.

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\debug\codeweaver-editor.exe'
$sample = Join-Path $PSScriptRoot 'sample3.txt'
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
  $counts.GetEnumerator() | Sort-Object Value -Descending | Select-Object -First 3 | ForEach-Object { "$($_.Key)x$($_.Value)" }
}

$runs = 4
for ($run = 1; $run -le $runs; $run++) {
  $err = Join-Path $PSScriptRoot "run-$run-err.log"
  $process = Start-Process -FilePath $exe -ArgumentList @($sample) `
    -RedirectStandardError $err -PassThru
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
  $colours = Save-Shot $handle (Join-Path $PSScriptRoot "run-$run.png")
  Write-Output "run $run : $($colours -join '  ')"
  Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
  Start-Sleep -Milliseconds 800
  if (Test-Path $err) {
    $lines = Get-Content $err | Where-Object { $_ -match 'PROBE' }
    foreach ($line in $lines) { Write-Output "    $line" }
  }
}
