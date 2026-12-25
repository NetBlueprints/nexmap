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
  public string Said { get { lock (said) return said.ToString(); } }
}
'@
$work = "$env:SystemDrive\Work"; [void](New-Item -ItemType Directory -Force $work)
$downloads = "$(DataFolder)\updates"
$talk = $null

# The released version, with the stand-in for its window.
function StartOver([string[]]$more = '/CURRENTUSER', [switch]$Real) {
  CloseAll
  Remove-Item $downloads -Recurse -Force -ErrorAction SilentlyContinue
  if ((Setup $From $more) -ne 0) { Bad "$From could not be installed" }
  $script:Program = "$(Folder)nexmap.exe"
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
  $talk.Said.Trim() -split "`n" | ForEach-Object { Write-Host "        $_" }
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
Is "it ends with" (Last) 'error *'
Is "part of the download is kept" @(Get-ChildItem $downloads -Filter *.part | Where-Object Length -gt 0).Count 1
IsAsBefore
Go; [void](UntilSaid '^ready')
Is "it carries on" ([regex]::Match($talk.Said, 'begins at (\d+)').Groups[1].Value) '[1-9]*'
PressInstall; Finish; IsUpdated

Begin "A damaged download"
StartOver; Go; [void](UntilSaid '^ready')
function Damage($file) { $open = [IO.File]::OpenWrite($file); $open.Position = 500000; $open.WriteByte(1); $open.WriteByte(2); $open.Close() }
$file = Join-Path $downloads "nexmap-$To-windows-x86_64-setup.exe"
Damage $file; PressInstall; Finish
Is "it ends with" (Last) 'error The download was damaged*'
IsAsBefore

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
Disk 100
StartOver '/CURRENTUSER', '/DIR=V:\NexMap'
Go; [void](UntilSaid '^ready')
$room = (Get-PSDrive V).Free - 5MB
[void](fsutil file createnew V:\full $room)
Copy-Item "$work\released.exe" $Program -Force -ErrorAction SilentlyContinue
PressInstall; Finish; UntilInstalled
"        room left: $((Get-PSDrive V).Free)"; Get-ChildItem V:\NexMap | Out-String | Write-Host
Shot c03-no-room
IsAsBefore
CloseAll; Remove-Item V:\full
Start-Process 'V:\NexMap\unins000.exe' '/SILENT' -Wait; Start-Sleep 3; NoDisk

Begin "The folder may not be written to"
StartOver; Go; [void](UntilSaid '^ready')
Copy-Item "$work\released.exe" "$work\keep.exe" -Force
$folder = (Folder).TrimEnd('\')
[void](icacls $folder /deny "${env:USERNAME}:(OI)(CI)(WD,AD,DC,DE)")
PressInstall; Finish; UntilInstalled
Shot c04-may-not
[void](icacls $folder /remove:d $env:USERNAME)
IsAsBefore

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
  $caught = WaitFor { (Test-Path $mark) -and (Get-Process nexmap -ErrorAction SilentlyContinue) } 60
  Get-Process nexmap -ErrorAction SilentlyContinue | Stop-Process -Force
  if ($caught) { Ok "start $n was stopped before its window" } else { Bad "start $n was not seen" }
  Start-Sleep 1
  Start-Process $Program
}
Start-Sleep 12; Shot c05-did-not-open
Is "a page says so" @(Get-ChildItem $downloads -Filter nexmap-did-not-open.html).Count 1
CloseAll

Begin "Projects"
Kept | Set-Content "$Out\kept-after.txt"
$changed = Compare-Object (Get-Content "$Out\kept-before.txt") (Get-Content "$Out\kept-after.txt")
if ($changed) { Bad "projects or settings were changed"; $changed | Out-String -Width 400 | Write-Host } else { Ok "projects and settings are as they were" }

Begin "Remove it while it is open"
StartOver -Real
Start-Process $Program; [void](WaitForWindow)
$gone = Start-Process "$(Folder)unins000.exe" '/SILENT', '/SUPPRESSMSGBOXES' -PassThru -Wait; Start-Sleep 4
"        it ended with $($gone.ExitCode)"
Shot c06-removed-while-open
Get-ChildItem (Split-Path $Program) -ErrorAction SilentlyContinue | Out-String | Write-Host
Is "Windows says" (Recorded) '*'
CloseAll

Begin "Remove what is made from this source"
if ((Setup 9.9.9) -ne 0) { Bad "could not be installed" }
Is "Windows says" (Recorded) 9.9.9
[void](New-Item -ItemType Directory -Force $downloads); Set-Content "$downloads\nexmap-9.9.9.part" x
Start-Process "$(Folder)unins000.exe" '/SILENT' -Wait; Start-Sleep 4
Is "left behind" "$(Traces)" ''
Is "downloads left" (Test-Path $downloads) False
Is "projects left" @(Get-ChildItem "$(Documents)\NexMap" -Filter *.nexmap).Count 4

Write-Host ""; Write-Host "$Failures wrong"
exit [int]($Failures -gt 0)
