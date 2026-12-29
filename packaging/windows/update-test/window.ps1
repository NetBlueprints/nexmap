# Uses the released app by its own window, updates it there and removes it.
. "$PSScriptRoot\common.ps1"
[void][Desk]::Screen(1920, 1080)
(New-Object -ComObject Shell.Application).MinimizeAll()
if ($env:ODD) { Begin "A person with an unusual name"; UseOddFolders }

Begin "Install $From"
Is "it ends with" (Setup $From) 0
Is "Windows says" (Recorded) $From
Is "it is in" (Folder) "$([Environment]::GetFolderPath('LocalApplicationData'))\Programs\NexMap\"
$exe = "$(Folder)nexmap.exe"

Begin "Open it"
Start-Process $exe
if (WaitForWindow) { Ok "its window is there" } else { Bad "no window" }
Shot 01-first
[void](Press 'Skip'); Start-Sleep 4; Place
Shot 02-design -Window

Begin "Save, close and open again"
$project = "$(Documents)\NexMap\Home network.nexmap"
$before = (Get-FileHash $project).Hash
[void](Press 'Add Firewall'); Start-Sleep 2
Shot 03-edited -Window
Keys '%{F4}'
if (WaitFor { -not (Get-Process nexmap -ErrorAction SilentlyContinue) } 15) { Ok "Alt+F4 closes it" } else { Bad "Alt+F4 did not close it"; Shot 03-open; CloseAll }
Start-Process explorer.exe "`"$project`""
if (WaitForWindow) { Ok "a double-click opens the file" } else { Bad "a double-click did not open it" }
Shot 04-again -Window
Is "its title says that it is not saved" (App).MainWindowTitle '*Home network*'
Keys '^s'; Start-Sleep 2
if ((Get-FileHash $project).Hash -ne $before) { Ok "Ctrl+S writes the file" } else { Bad "Ctrl+S did not write the file" }
Shot 05-saved -Window

Begin "Export"
foreach ($kind in 'png', 'pdf') {
  Keys '^e'; Start-Sleep 2
  if ($kind -eq 'pdf') { [void](Press 'PDF.*'); Start-Sleep 2 }
  Shot "06-$kind" -Window
  [void](Press 'Save as*'); Start-Sleep 3
  Shot "07-$kind"
  # As it is offered. Before 0.4.0 the folder was not always the person's own.
  $offered = if ([version]$From -lt [version]'0.4.0' ) { "$env:USERPROFILE\Documents" } else { Documents }
  $file = "$offered\Home network.$kind"
  Keys '{ENTER}'
  if (WaitFor { (Test-Path -LiteralPath $file) -and (Get-Item -LiteralPath $file).Length -gt 0 } 20) { Ok "saved $((Get-Item -LiteralPath $file).Length) bytes" } else { Bad "no $kind" }
  Start-Sleep 1; Shot "08-$kind" -Window
  if (Test-Path -LiteralPath $file) { Copy-Item -LiteralPath $file "$Out\exported.$kind" }
}
Begin "Export over a file that is there"
$old = (Get-Item -LiteralPath $file -ErrorAction SilentlyContinue)?.LastWriteTime
Keys '^e'; Start-Sleep 2; [void](Press 'PDF.*'); Start-Sleep 2; [void](Press 'Save as*'); Start-Sleep 3
Keys '{ENTER}'; Start-Sleep 2; Shot 08-again; Keys '%y'; Start-Sleep 3; Shot 08-again-after
if ((Get-Item -LiteralPath $file -ErrorAction SilentlyContinue)?.LastWriteTime -ne $old) { Ok "Windows asks, and it is written again" } else { Bad "it was not written again" }

Begin "Update in the window, with another one open"
Copy-Item "$Dist\written\Harbour office.nexmap" "$(Documents)\NexMap\"
Start-Process explorer.exe "`"$(Documents)\NexMap\Harbour office.nexmap`""; Start-Sleep 7
$second = App
Is "windows" @(Get-Process nexmap).Count 2
# $env:OWN is set when the first version is made from this source, whatever its number.
if ($env:OWN -or [version]$From -ge [version]'0.4.0') {
  $one, $two = (Get-Process nexmap | Where-Object Id -NE $second.Id), $second | ForEach-Object {
    $r = New-Object Desk+Rect; [void][Desk]::GetWindowRect($_.MainWindowHandle, [ref]$r); $r
  }
  Is "the second is beside the first" "$($two.Left - $one.Left) $($two.Top - $one.Top)" '2? 2?'
  Shot 09-beside
}
Place 1100 700
[void](Press 'Add Server'); Start-Sleep 5
Is "its title says that it is not saved" (App).MainWindowTitle '*Harbour office*'
Shot 09-second
$first = Get-Process nexmap | Where-Object Id -NE $second.Id
[void][Desk]::SetForegroundWindow($first.MainWindowHandle); Start-Sleep 1
Keys '^+h'; Start-Sleep 2
$script:Only = $first.Id
# In 0.7.0 and 0.7.1 the note about the last export lies over the button that installs.
$note = Parts | Where-Object { $_.Current.Name -eq 'Show in folder' } | Select-Object -Last 1
if ($note) { $r = $note.Current.BoundingRectangle; ClickAt ([int]($r.Right + 21)) ([int]($r.Y + $r.Height / 2)) }
Keys '^k'; Start-Sleep 1; Keys 'check for updates'; Start-Sleep 1; Keys '{ENTER}'
if (WaitFor { @(Tell $first.MainWindowHandle) -match "'Download'" } 30) { Ok "it found the new version" } else { Bad "it found nothing" }
Shot 10-found
[void](Press 'Download')
$got = WaitFor { @(Tell $first.MainWindowHandle) -match "'Install and reopen'" } 180
Shot 11-ready
Is "downloaded" (Get-ChildItem "$(DataFolder)\updates" -Filter '*.exe').Name "nexmap-$To-*"
Kept | Set-Content "$Out\before.txt"
[void](Press 'Install and reopen')
Start-Sleep 2; Shot 12-installing
$script:Only = $null
if (WaitFor { (Recorded) -eq $To -and (App) } 120) { Ok "it opened again" } else { Bad "it did not open again" }
Start-Sleep 12; Shot 13-reopened
Is "Windows says" (Recorded) $To
Is "what runs now" (App).Path $exe
Is "windows" @(Get-Process nexmap).Count 1
if (Shows 'Unsaved work: 1') { Ok "the other window's work is there to recover" } else { Bad "the other window's work is not there" }
Is "downloads left" "$(Get-ChildItem "$(DataFolder)\updates" -ErrorAction SilentlyContinue | ForEach-Object Name)" ''
Kept | Set-Content "$Out\after.txt"
$changed = Compare-Object (Get-Content "$Out\before.txt") (Get-Content "$Out\after.txt")
if ($changed) { Bad "projects or settings were changed"; $changed | Out-String -Width 400 | Write-Host } else { Ok "projects and settings are as they were" }

Begin "Remove it"
CloseAll
Start-Process "$(Folder)unins000.exe" '/SILENT' -Wait; Start-Sleep 5
$left = @(Traces)
# Versions before 0.4.0 leave this, empty, when they are removed.
if ([version]$To -lt [version]'0.4.0') { $left = @($left | Where-Object { $_ -ne 'HKCU:\Software\Classes\.nexmap' }) }
Is "left behind" "$left" ''
Get-ChildItem (DataFolder) -Recurse | ForEach-Object { "        $($_.FullName)" }
if (Test-Path $project) { Ok "projects stay" } else { Bad "a project is gone" }

Write-Host ""; Write-Host "$Failures wrong"
exit [int]($Failures -gt 0)
