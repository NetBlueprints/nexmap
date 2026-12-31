# Updates the app in every way that can go right or wrong.
#
# The released app is installed, and its program replaced by examples/update.rs, which takes
# the same steps as the window. Everything after that is real: the release page, the
# signature, the installer, and what is opened at the end.
. "$PSScriptRoot\common.ps1"
Add-Type @'
using System;
using System.Diagnostics;
using System.Text;
public class Talk {
  public Process It = new Process();
  StringBuilder said = new StringBuilder();
  public Talk(string program, string words, string[] settings) {
    It.StartInfo = new ProcessStartInfo(program, words) { UseShellExecute = false, CreateNoWindow = true,
      RedirectStandardInput = true, RedirectStandardOutput = true, StandardOutputEncoding = Encoding.UTF8 };
    foreach (string one in settings) { int at = one.IndexOf('='); It.StartInfo.Environment[one.Substring(0, at)] = one.Substring(at + 1); }
    It.OutputDataReceived += (from, line) => { lock (said) said.AppendLine(line.Data); };
    It.Start(); It.BeginOutputReadLine();
  }
  // Ends every NexMap as soon as one has noted that it starts, before it has a window.
  public static bool Catch(string mark, int seconds) {
    DateTime end = DateTime.Now.AddSeconds(seconds);
    while (DateTime.Now < end) {
      System.IO.FileInfo noted = new System.IO.FileInfo(mark);
      if (noted.Exists && noted.Length > 0) {
        foreach (Process one in Process.GetProcessesByName("nexmap")) { one.Kill(); one.WaitForExit(); }
        return System.IO.File.Exists(mark);
      }
      System.Threading.Thread.Sleep(1);
    }
    return false;
  }
  public string Said { get { lock (said) return said.ToString(); } }
}
'@
# So that a page is seen, and not the browser's welcome.
[void](New-Item -Force HKLM:\Software\Policies\Microsoft\Edge)
Set-ItemProperty HKLM:\Software\Policies\Microsoft\Edge HideFirstRunExperience 1 -Type DWord
[void][Desk]::Screen(1920, 1080)
$work = "$env:SystemDrive\Work"; [void](New-Item -ItemType Directory -Force $work)
$downloads = "$(DataFolder)\updates"
$talk = $null

# The released version, with the stand-in for its window.
function StartOver([string[]]$more = '/CURRENTUSER', [switch]$Real, [switch]$Everyone) {
  CloseAll
  # Only one at a time, so that it is clear which is which.
  if ($Everyone) { Start-Process "$(Folder)unins000.exe" '/SILENT' -Wait; Start-Sleep 4 }
  Remove-Item $downloads -Recurse -Force -ErrorAction SilentlyContinue
  if ((Setup $From $more) -ne 0) { Bad "$From could not be installed" }
  $script:Program = "$(Folder $(if ($Everyone) { 'HKLM:' } else { 'HKCU:' }))nexmap.exe"
  Copy-Item $Program "$work\released.exe" -Force
  if (-not $Real) { Copy-Item "$Dist\driver.exe" $Program -Force }
}
# Go [name=value ...]: begins an update, which stops before it installs.
function Go([string[]]$settings = @(), $folder = $downloads) {
  $script:talk = New-Object Talk $Program, "go `"$folder`"", (@("NEXMAP_TEST_FROM=$From") + $settings)
}
function UntilSaid($words, $seconds = 180) {
  [void](WaitFor { $talk.Said -match "(?m)$words" -or $talk.It.HasExited } $seconds)
  Start-Sleep -Milliseconds 300
  $talk.Said -match "(?m)$words"
}
function PressInstall { $talk.It.StandardInput.WriteLine() }
function Finish($seconds = 120) {
  if (-not $talk.It.WaitForExit($seconds * 1000)) { Bad "it had not finished after $seconds seconds"; $talk.It.Kill() }
  Start-Sleep 1
  $talk.Said.Trim() -split "`r?`n" | ForEach-Object { Write-Host "        $_" }
}
function Last { ($talk.Said -split "`r?`n") -match '^(installed|by hand|error|newest)' | Select-Object -Last 1 }
# Whatever the installer does, it is over once nothing of ours is running but the app.
function UntilInstalled { Start-Sleep 2; [void](WaitFor { -not (Get-Process nexmap-helper -ErrorAction SilentlyContinue) } 120); Start-Sleep 2 }
function Says($program) { $env:NEXMAP_TEST_FROM = $From; & $program --version | Out-String -NoNewline | ForEach-Object Trim }
function IsUpdated {
  UntilInstalled
  Is "Windows says" (Recorded) $To
  Is "the program says" (Says $Program) "NexMap $To"
  if (WaitForWindow) { Ok "it opened again" } else { Bad "it did not open again" }
  Start-Sleep 6
  Is "downloads left" "$(Get-ChildItem $downloads -ErrorAction SilentlyContinue | ForEach-Object Name)" ''
}
function IsAsBefore { Is "Windows says" (Recorded) $From; Is "the program says" (Says $Program) "NexMap $From" }

Begin "Projects of $From"
[void](New-Item -ItemType Directory -Force "$(Documents)\NexMap", (DataFolder))
Copy-Item "$Dist\written\*.nexmap" "$(Documents)\NexMap"
Copy-Item "$Dist\written\catalogue.sqlite" (DataFolder)
StartOver -Real
Start-Process $Program; [void](WaitForWindow); Start-Sleep 5; Shot c00-released; CloseAll
Kept | Set-Content "$Out\kept-before.txt"

Begin "Update"
StartOver; Go
if (UntilSaid '^ready') { Ok "downloaded and checked" } else { Bad "no download" }
PressInstall; Finish
Is "it ends with" (Last) installed
IsUpdated
Shot c01-updated

Begin "The network goes away halfway"
StartOver; Go 'NEXMAP_TEST_SLOW=1'
[void](UntilSaid '^begins'); Start-Sleep 2
$rule = New-NetFirewallRule -DisplayName away -Direction Outbound -Program $Program -Action Block
Finish 90
Remove-NetFirewallRule -DisplayName away
Is "it ends with" (Last) 'error The connection was lost.*'
Is "part of the download is kept" @(Get-ChildItem $downloads -Filter *.part | Where-Object Length -gt 0).Count 1
IsAsBefore
Go; [void](UntilSaid '^ready')
Is "it carries on" ([regex]::Match($talk.Said, 'begins at (\d+)').Groups[1].Value) '[1-9]*'
PressInstall; Finish; IsUpdated

Begin "A damaged download"
StartOver; Go; [void](UntilSaid '^ready')
function Damage($file) { $open = [IO.File]::Open($file, 'Open', 'ReadWrite'); $open.Position = 500000; $was = $open.ReadByte(); $open.Position = 500000; $open.WriteByte($was -bxor 1); $open.Close() }
$file = Join-Path $downloads "nexmap-$To-windows-x86_64-setup.exe"
Damage $file; PressInstall; Finish
Is "it ends with" (Last) 'error The download was damaged*'
IsAsBefore

Begin "Installed for everyone"
StartOver '/ALLUSERS' -Everyone
Is "it is in" $Program "$env:ProgramFiles\NexMap\nexmap.exe"
Go; [void](UntilSaid '^ready'); PressInstall; Finish; UntilInstalled
Is "Windows says" (Recorded HKLM:) $To
Is "for this person alone" (Recorded) ''
if (WaitForWindow) { Ok "it opened again" } else { Bad "it did not open again" }
CloseAll
Start-Process "$env:ProgramFiles\NexMap\unins000.exe" '/SILENT' -Wait; Start-Sleep 4
Is "left behind" (Test-Path "$env:ProgramFiles\NexMap") False

Begin "Damaged after NexMap has closed"
StartOver; Go 'NEXMAP_TEST_STAY=1'; [void](UntilSaid '^ready'); PressInstall; Finish
$size = (Get-Item $file).Length; $sha = (Get-FileHash $file).Hash.ToLower()
Damage $file
$env:NEXMAP_TEST_FROM = $From
Copy-Item "$work\released.exe" $Program -Force
$null | & "$downloads\nexmap-helper.exe" --finish-update $file $size $sha /CURRENTUSER $Program
if (WaitForWindow) { Ok "the old one opened again" } else { Bad "nothing opened" }
Start-Sleep 6; Shot c02-not-installed
IsAsBefore

Begin "No room for the download"
function Disk($size) {
  "create vdisk file=$work\disk.vhd maximum=$size type=fixed`nattach vdisk`ncreate partition primary`nformat fs=ntfs quick`nassign letter=V" |
    Set-Content "$work\disk.txt"
  [void](diskpart /s "$work\disk.txt"); Start-Sleep 2
}
function NoDisk { "select vdisk file=$work\disk.vhd`ndetach vdisk" | Set-Content "$work\disk.txt"; [void](diskpart /s "$work\disk.txt"); Remove-Item "$work\disk.vhd" }
StartOver; Disk 12
Go -folder V:\updates; Finish
Is "it ends with" (Last) 'error The disk is full.*'
IsAsBefore
NoDisk

Begin "No room for the new version"
Disk 300
StartOver '/CURRENTUSER', '/DIR=V:\NexMap'
Go; [void](UntilSaid '^ready')
$room = (Get-PSDrive V).Free - 5MB
[void](fsutil file createnew V:\full $room)
PressInstall; Finish; UntilInstalled
"        room left: $((Get-PSDrive V).Free)"; Get-ChildItem V:\NexMap | Out-String | Write-Host
IsAsBefore
CloseAll; Remove-Item V:\full
Start-Process 'V:\NexMap\unins000.exe' '/SILENT' -Wait; Start-Sleep 3; NoDisk

Begin "The folder may not be written to"
StartOver; Go; [void](UntilSaid '^ready')
$folder = (Folder).TrimEnd('\')
[void](icacls $folder /deny "${env:USERNAME}:(OI)(CI)(WD,AD,DC,DE)")
PressInstall; Finish; UntilInstalled
[void](icacls $folder /remove:d $env:USERNAME)
IsAsBefore
CloseAll; Copy-Item "$work\released.exe" $Program -Force
Start-Process $Program; [void](WaitForWindow); Start-Sleep 6; Shot c04-may-not
# Before 0.4.0 this waited behind the question about looking for new versions.
if ([version]$From -ge [version]'0.4.0') { if (Shows "$To was not installed") { Ok "it says so" } else { Bad "it does not say so" } }

Begin "A newer version than that is there"
StartOver; Go; [void](UntilSaid '^ready')
Is "9.9.9 is installed" (Setup 9.9.9 '/CURRENTUSER', '/NOCLOSEAPPLICATIONS') '*'
Is "Windows says" (Recorded) '*'
if ((Recorded) -ne '9.9.9') { Copy-Item "$Dist\future.exe" "$work\future.exe"; Rename-Item $Program nexmap.old; Copy-Item "$Dist\future.exe" $Program }
PressInstall; Finish; UntilInstalled
Is "the program says" (Says $Program) 'NexMap 9.9.9'
Remove-Item "$(Folder)nexmap.old" -ErrorAction SilentlyContinue

Begin "The new version does not open"
StartOver; Go; [void](UntilSaid '^ready'); PressInstall; Finish
foreach ($n in 1, 2) {
  $mark = "$downloads\nexmap-start-$n"
  if ([Talk]::Catch($mark, 60)) { Ok "start $n was ended before its window" } else { Bad "start $n was not seen" }
  Start-Process $Program
}
# It goes away once the third start has shown its window after all.
if (WaitFor { Test-Path "$downloads\nexmap-did-not-open.html" } 15) { Ok "a page says so" } else { Bad "no page says so" }
Start-Sleep 8; Shot c05-did-not-open
CloseAll

Begin "Projects"
Kept | Set-Content "$Out\kept-after.txt"
$changed = Compare-Object (Get-Content "$Out\kept-before.txt") (Get-Content "$Out\kept-after.txt")
if ($changed) { Bad "projects or settings were changed"; $changed | Out-String -Width 400 | Write-Host } else { Ok "projects and settings are as they were" }

Begin "Remove what is made from this source"
CloseAll
if ((Setup 9.9.9) -ne 0) { Bad "could not be installed" }
Is "Windows says" (Recorded) 9.9.9
# It is open, and Windows would then forget it and leave the program behind.
Copy-Item "$work\released.exe" $Program -Force
Start-Process $Program; [void](WaitForWindow)
function Remove { (Start-Process "$(Folder)unins000.exe" '/SILENT', '/SUPPRESSMSGBOXES' -PassThru -Wait).ExitCode; Start-Sleep 4 }
Is "while it is open" (Remove) '[1-9]*'
Is "Windows says" (Recorded) 9.9.9
Start-Process "$(Folder)unins000.exe" '/SILENT'; Start-Sleep 5; Shot c06-remove-while-open
Get-Process _unins*, unins000 -ErrorAction SilentlyContinue | Stop-Process -Force
CloseAll
[void](New-Item -ItemType Directory -Force $downloads); Set-Content "$downloads\nexmap-9.9.9.part" x
Is "once it is closed" (Remove) 0
Is "left behind" "$(Traces)" ''
Is "downloads left" (Test-Path $downloads) False
Is "projects left" @(Get-ChildItem "$(Documents)\NexMap" -Filter *.nexmap).Count 4

Write-Host ""; Write-Host "$Failures wrong"
exit [int]($Failures -gt 0)
