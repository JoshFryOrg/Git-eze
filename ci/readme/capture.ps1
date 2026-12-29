# Refreshes the README's pictures from the real app (Windows): `pwsh ci/readme/capture.ps1 [-Exe <git-eze.exe>]`.
# Builds the made-up repository (demo-repo.sh, through Git Bash), runs the app on it with throwaway settings (no
# author pictures, so nothing is fetched), sizes the window, drives it with posted window messages (never the real
# mouse) and saves each picture to docs/images/. Run it before each release and after any change to a pictured
# screen (RELEASING.md); then look at every picture before committing it.
# Started where nothing takes its output (a hidden desktop), it stops silently: send the output to a file.
param(
  [string]$Exe = "target\release\git-eze.exe",
  [int]$Width = 1400,
  [int]$Height = 860,
  # Internal: one theme's pictures. A second start of the app from the same PowerShell draws only black, so
  # each theme runs in its own.
  [string]$Theme = ""
)
$ErrorActionPreference = "Stop"
$root = Resolve-Path "$PSScriptRoot\..\.."
$exeArg = $Exe
$exe = Resolve-Path (Join-Path $root $Exe)
$out = Join-Path $root "docs\images"
$work = Join-Path ([IO.Path]::GetTempPath()) "git-eze-readme"
New-Item -ItemType Directory -Force $out | Out-Null

Add-Type -AssemblyName System.Drawing
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class ReadmeWin {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint f);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int cx, int cy, uint f);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  delegate bool Each(IntPtr h, IntPtr l);
  [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr l);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr h, out uint p);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  // The window a person sees. Process.MainWindowHandle can name a blank helper window instead.
  public static IntPtr Shown(uint pid) {
    IntPtr found = IntPtr.Zero;
    EnumWindows((h, l) => {
      uint p; RECT r; GetWindowThreadProcessId(h, out p);
      if (p != pid || !IsWindowVisible(h) || !GetWindowRect(h, out r) || r.R - r.L < 100) return true;
      found = h; return false;
    }, IntPtr.Zero);
    return found;
  }
}
"@

# Real pixels: on a scaled screen (150%) Windows otherwise lies about sizes and the pictures come out cropped.
# Sizes and clicks below are for 100%, multiplied by the screen's scale, and each picture is saved at 100%.
[ReadmeWin]::SetProcessDPIAware() | Out-Null
$script:scale = 1.0

# Only the copy this script started (the built exe), never a Git-eze the user has open.
function Get-OurApp { Get-Process git-eze -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq "$exe" } }
# Waits for the old copy to exit, or the next start finds its dying window and pictures it black.
function Stop-OurApp {
  Get-OurApp | Stop-Process -Force
  for ($i = 0; $i -lt 50 -and (Get-OurApp); $i++) { Start-Sleep -Milliseconds 200 }
}
function Get-AppWindow {
  for ($i = 0; $i -lt 100; $i++) {
    foreach ($p in Get-OurApp) {
      $h = [ReadmeWin]::Shown($p.Id)
      if ($h -ne [IntPtr]::Zero) { return $h }
    }
    Start-Sleep -Milliseconds 200
  }
  throw "the app's window did not open"
}
function Save-Picture([string]$name, [int]$tries = 0) {
  $h = Get-AppWindow
  $r = New-Object ReadmeWin+RECT
  [ReadmeWin]::GetWindowRect($h, [ref]$r) | Out-Null
  $bmp = New-Object System.Drawing.Bitmap ($r.R - $r.L), ($r.B - $r.T)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $dc = $g.GetHdc()
  [ReadmeWin]::PrintWindow($h, $dc, 2) | Out-Null
  $g.ReleaseHdc($dc)
  # A window that has not drawn its first frame yet pictures black: wait for it.
  if ($bmp.GetPixel([int]($bmp.Width / 2), 60).ToArgb() -eq -16777216 -and $tries -lt 40) {
    $g.Dispose(); $bmp.Dispose()
    [ReadmeWin]::PostMessage($h, 0x200, 0, (Lp 5 5)) | Out-Null
    Start-Sleep -Milliseconds 500
    return Save-Picture $name ($tries + 1)
  }
  $small = New-Object System.Drawing.Bitmap $Width, $Height
  $s = [System.Drawing.Graphics]::FromImage($small)
  $s.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
  $s.DrawImage($bmp, 0, 0, $Width, $Height)
  $small.Save((Join-Path $out "$name.png"), [System.Drawing.Imaging.ImageFormat]::Png)
  $s.Dispose(); $small.Dispose(); $g.Dispose(); $bmp.Dispose()
  Write-Host "saved docs/images/$name.png"
}
function Lp([int]$x, [int]$y) { [IntPtr](($y -shl 16) -bor ($x -band 0xffff)) }
# Client coordinates: (0, 0) is the top left of the window's content, below its title bar.
function Send-Click([int]$x, [int]$y) {
  $h = Get-AppWindow
  $x = [int]($x * $script:scale); $y = [int]($y * $script:scale)
  [ReadmeWin]::PostMessage($h, 0x200, 0, (Lp $x $y)) | Out-Null; Start-Sleep -Milliseconds 150
  [ReadmeWin]::PostMessage($h, 0x201, 1, (Lp $x $y)) | Out-Null; Start-Sleep -Milliseconds 60
  [ReadmeWin]::PostMessage($h, 0x202, 0, (Lp $x $y)) | Out-Null; Start-Sleep -Milliseconds 700
}
function Start-App([string]$theme) {
  Stop-OurApp
  $cfg = Join-Path $work "config"
  Remove-Item $cfg, (Join-Path $work "cache"), (Join-Path $work "data") -Recurse -Force -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force $cfg | Out-Null
  "theme = `"$theme`"`nno_avatars = true`nwelcome_done = true`nno_update_check = true`n" | Set-Content -NoNewline (Join-Path $cfg "settings.toml")
  $env:GIT_EZE_CONFIG_DIR = $cfg
  $env:GIT_EZE_CACHE_DIR = Join-Path $work "cache"
  $env:GIT_EZE_DATA_DIR = Join-Path $work "data"
  # No console: a debug build would open one, on top of whatever the user is doing.
  $i = [Diagnostics.ProcessStartInfo]::new($exe, "`"$(Join-Path $work 'demo\weather-station')`"")
  $i.UseShellExecute = $false; $i.CreateNoWindow = $true
  [Diagnostics.Process]::Start($i) | Out-Null
  $h = Get-AppWindow
  $script:scale = [ReadmeWin]::GetDpiForWindow($h) / 96
  [ReadmeWin]::SetWindowPos($h, [IntPtr]::Zero, 40, 40, [int]($Width * $script:scale), [int]($Height * $script:scale), 0x0044) | Out-Null # SHOWWINDOW | NOZORDER
  Start-Sleep -Seconds 6
}

if ($Theme -eq "light") {
  Start-App "light"
  Save-Picture "main-window-light"
  Stop-OurApp
  exit 0
}
if ($Theme -eq "dark") {
  Start-App "dark"
  Save-Picture "main-window"
  # "Forecast tomorrow from the last week" (the eighth commit row), then, once its file list has
  # loaded, its changed file: the diff.
  Send-Click 600 377
  Start-Sleep -Seconds 2
  # The first click on the freshly loaded list only takes the pointer; the second opens the diff.
  Send-Click 1150 336
  Start-Sleep -Seconds 1
  Send-Click 1150 336
  Start-Sleep -Seconds 3
  Save-Picture "diff"
  Stop-OurApp
  exit 0
}

& "$env:ProgramFiles\Git\bin\bash.exe" (Join-Path $PSScriptRoot "demo-repo.sh") ((Join-Path $work "demo") -replace '\\', '/')
if ($LASTEXITCODE -ne 0) { throw "demo-repo.sh failed" }
foreach ($t in "dark", "light") {
  pwsh -NoProfile -File $PSCommandPath -Exe $exeArg -Width $Width -Height $Height -Theme $t
  if ($LASTEXITCODE -ne 0) { throw "the $t pictures failed" }
}
