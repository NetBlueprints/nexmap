# What cases.ps1 and window.ps1 share. $From and $To are versions, $Dist holds what the
# workflow gathers, and $Out gets the pictures.
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version 3
$From = $env:FROM; $To = $env:TO; $Dist = $env:DIST; $Out = $env:OUT
$Failures = 0
Add-Type -AssemblyName System.Windows.Forms, System.Drawing, UIAutomationClient, UIAutomationTypes
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Desk {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32")] public static extern bool SetProcessDPIAware();
  [DllImport("user32")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32")] public static extern bool GetWindowRect(IntPtr w, out Rect r);
  [DllImport("user32")] public static extern bool MoveWindow(IntPtr w, int x, int y, int cx, int cy, bool paint);
  [DllImport("user32")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32")] public static extern void mouse_event(uint what, int x, int y, int data, UIntPtr more);
  [DllImport("user32")] public static extern bool PostMessage(IntPtr w, uint what, IntPtr a, IntPtr b);
  [DllImport("user32")] public static extern int GetDpiForWindow(IntPtr w);
  [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct Mode {
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Name;
    public short Spec, Driver, Size, Extra; public int Fields, X, Y, Orientation, Output;
    public short Colour, Duplex, YRes, TT, Collate;
    [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 32)] public string Form;
    public short LogPixels; public int Bits, Width, Height, Flags, Frequency, A, B, C, D, E, F, G, H;
  }
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int EnumDisplaySettingsW(string d, int n, ref Mode m);
  [DllImport("user32", CharSet = CharSet.Unicode)] static extern int ChangeDisplaySettingsW(ref Mode m, int flags);
  public static int Screen(int width, int height) {
    Mode m = new Mode(); m.Size = (short)Marshal.SizeOf(m);
    if (EnumDisplaySettingsW(null, -1, ref m) == 0) return -9;
    m.Width = width; m.Height = height; m.Fields = 0x180000;
    return ChangeDisplaySettingsW(ref m, 0);
  }
}
'@
[void][Desk]::SetProcessDPIAware()

function Ok($words) { Write-Host "  ok    $words" }
function Bad($words) { Write-Host "  WRONG $words"; $script:Failures++ }
# Is <what> <found> <expected pattern>
function Is($what, $found, $pattern) {
  if ("$found" -like $pattern) { Ok "${what}: $found" } else { Bad "${what}: found '$found', expected '$pattern'" }
}
function Begin($words) { Write-Host ""; Write-Host "== $words" }
function WaitFor([scriptblock]$what, $seconds = 60) {
  $end = (Get-Date).AddSeconds($seconds)
  while ((Get-Date) -lt $end) { if (& $what) { return $true }; Start-Sleep -Milliseconds 200 }
  return [bool](& $what)
}

function Shot($name, [switch]$Window) {
  $area = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  if ($Window -and (App)) {
    $r = New-Object Desk+Rect; [void][Desk]::GetWindowRect((App).MainWindowHandle, [ref]$r)
    $area = [System.Drawing.Rectangle]::Intersect($area, [System.Drawing.Rectangle]::FromLTRB($r.Left, $r.Top, $r.Right, $r.Bottom))
  }
  $picture = New-Object System.Drawing.Bitmap $area.Width, $area.Height
  $draw = [System.Drawing.Graphics]::FromImage($picture)
  $draw.CopyFromScreen($area.Location, [System.Drawing.Point]::Empty, $area.Size)
  $picture.Save((Join-Path $Out "$name.png")); $draw.Dispose(); $picture.Dispose()
}

# The newest running NexMap that has a window, or the one that $Only names.
$Only = $null
function App {
  Get-Process nexmap -ErrorAction SilentlyContinue |
    Where-Object { $_.MainWindowHandle -ne 0 -and (-not $script:Only -or $_.Id -eq $script:Only) } |
    Sort-Object StartTime -Descending | Select-Object -First 1
}
function WaitForWindow($seconds = 60) {
  $there = WaitFor { [bool](App) } $seconds
  Start-Sleep 4
  if ($there) { [void][Desk]::SetForegroundWindow((App).MainWindowHandle) }
  return $there
}
function Place($width = 1280, $height = 840) {
  [void][Desk]::MoveWindow((App).MainWindowHandle, 40, 40, $width, $height, $true); Start-Sleep 1
}
# Within the window.
function Click($x, $y, [switch]$Double, [switch]$Right) {
  $r = New-Object Desk+Rect; [void][Desk]::GetWindowRect((App).MainWindowHandle, [ref]$r)
  ClickAt ($r.Left + $x) ($r.Top + $y) -Double:$Double -Right:$Right
}
function ClickAt($x, $y, [switch]$Double, [switch]$Right) {
  [void][Desk]::SetCursorPos($x, $y); Start-Sleep -Milliseconds 300
  $down, $up = if ($Right) { 8, 16 } else { 2, 4 }
  foreach ($n in 1..$(if ($Double) { 2 } else { 1 })) {
    [Desk]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 40
    [Desk]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 60
  }
  Start-Sleep -Milliseconds 700
}
function Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 700 }

# What a screen reader is told is in a window.
function Parts($handle = (App).MainWindowHandle) {
  $root = [System.Windows.Automation.AutomationElement]::FromHandle($handle)
  $root.FindAll([System.Windows.Automation.TreeScope]::Descendants, [System.Windows.Automation.Condition]::TrueCondition)
}
function Tell($handle = (App).MainWindowHandle) {
  foreach ($part in (Parts $handle)) {
    $c = $part.Current; $r = $c.BoundingRectangle
    if ($c.Name) { "{0} '{1}' {2:0},{3:0} {4:0}x{5:0}" -f $c.ControlType.ProgrammaticName.Replace('ControlType.', ''), $c.Name, $r.X, $r.Y, $r.Width, $r.Height }
  }
}
# Presses what has this name, by the mouse. False if there is no such thing.
function Press($name, $seconds = 20) {
  $found = $null
  [void](WaitFor {
    try { $script:found = Parts | Where-Object { $_.Current.Name -like $name -and -not $_.Current.BoundingRectangle.IsEmpty } | Select-Object -Last 1 } catch { $script:found = $null }
    [bool]$script:found } $seconds)
  if (-not $script:found) { Bad "nothing is called '$name'"; return $false }
  $r = $script:found.Current.BoundingRectangle
  ClickAt ([int]($r.X + $r.Width / 2)) ([int]($r.Y + $r.Height / 2))
  return $true
}

$Entry = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{6C1C1B0E-6F0B-4B7C-9B0D-0F6E6B2E51A7}_is1'
function Recorded($hive = 'HKCU:') { (Get-ItemProperty "$hive\$Entry" -ErrorAction SilentlyContinue)?.DisplayVersion }
# A window begins to tell only when it is first asked, so it is asked again for a while.
function Shows($words, $seconds = 15) { WaitFor { [bool](Tell | Select-String -SimpleMatch $words) } $seconds }
function Folder($hive = 'HKCU:') { (Get-ItemProperty "$hive\$Entry" -ErrorAction SilentlyContinue)?.InstallLocation }

# Moves the person's folders to somewhere with spaces and letters that English lacks, as
# they are when the person's name has them.
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Known {
  [DllImport("shell32", CharSet = CharSet.Unicode)]
  static extern int SHSetKnownFolderPath(ref Guid id, uint flags, IntPtr token, string path);
  public static int Move(string id, string path) { Guid g = new Guid(id); return SHSetKnownFolderPath(ref g, 0, IntPtr.Zero, path); }
}
'@
function UseOddFolders {
  $odd = Join-Path $env:SystemDrive "People\Zoë Müller & Søn (Łódź)"
  foreach ($one in @('{FDD39AD0-238F-46AF-ADB4-6C85480369C7}', 'Documents'), @('{3EB685DB-65F9-4CF6-A03A-E3EF65729F3D}', 'AppData\Roaming')) {
    [void](New-Item -ItemType Directory -Force "$odd\$($one[1])")
    Is "folder $($one[1])" ([Known]::Move($one[0], "$odd\$($one[1])")) 0
  }
}
function Documents { [Environment]::GetFolderPath('MyDocuments') }
function DataFolder { "$([Environment]::GetFolderPath('ApplicationData'))\nexmap" }
function Kept { python "$PSScriptRoot\..\..\update-test\kept.py" "$(DataFolder)\catalogue.sqlite" "$(Documents)\NexMap" }
function Setup($version, [string[]]$more = '/CURRENTUSER') {
  $done = Start-Process "$Dist\nexmap-$version-windows-x86_64-setup.exe" (@('/SILENT', '/SUPPRESSMSGBOXES', '/NORESTART') + $more) -PassThru -Wait
  $done.ExitCode
}
function CloseAll { Get-Process nexmap, nexmap-helper -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1 }
# What the app has put on this computer besides the person's own things.
function Traces {
  if (Test-Path "HKCU:\$Entry") { "HKCU:\$Entry" }
  foreach ($key in '.nexmap', 'NexMap.Project') { if (Test-Path "HKCU:\Software\Classes\$key") { "HKCU:\Software\Classes\$key" } }
  foreach ($place in 'LocalApplicationData', 'Programs', 'DesktopDirectory') {
    Get-ChildItem ([Environment]::GetFolderPath($place)) -Recurse -Force -Include 'NexMap', 'NexMap.lnk', 'nexmap.exe', 'unins000.*' -ErrorAction SilentlyContinue |
      ForEach-Object FullName
  }
}
