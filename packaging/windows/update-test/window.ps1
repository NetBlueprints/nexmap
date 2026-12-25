. "$PSScriptRoot\common.ps1"
"screen: $([Desk]::Screen(1920,1080))"
$setup = "$Dist\nexmap-$From-windows-x86_64-setup.exe"
(New-Object -ComObject Shell.Application).MinimizeAll(); Start-Sleep 2
# As a browser leaves it.
Set-Content "${setup}:Zone.Identifier" "[ZoneTransfer]`r`nZoneId=3`r`nReferrerUrl=https://github.com/`r`nHostUrl=https://github.com/"
Start-Process explorer.exe $setup
Start-Sleep 12
Shot w0-smartscreen
Get-Process | Where-Object MainWindowTitle | Format-Table Id, ProcessName, MainWindowTitle | Out-Host
function Wizard { Get-Process *setup* | Where-Object { $_.MainWindowHandle -ne 0 } | Select-Object -Last 1 }
ClickAt 746 380; Start-Sleep 1; Shot w0-moreinfo
ClickAt 1010 707; Start-Sleep 6
"wizard after Run anyway: $([bool](Wizard))"
if (-not (Wizard)) { Start-Process $setup; Start-Sleep 5; Shot w0-setup }
foreach ($step in 1..8) {
  if (-not (Wizard)) { break }
  $w = (Wizard).MainWindowHandle
  "--- step $step"; Tell $w | Out-Host
  Shot "w$step"
  $next = $null
  foreach ($want in 'Install for me only*', 'I accept the agreement', 'Next', 'Install', 'Finish') {
    $next = Parts $w | Where-Object { $_.Current.Name -like $want -and $_.Current.IsEnabled } | Select-Object -First 1
    if ($next) {
      $r = $next.Current.BoundingRectangle; "press $($next.Current.Name)"
      ClickAt ([int]($r.X + $r.Width / 2)) ([int]($r.Y + $r.Height / 2))
      if ($want -ne 'I accept the agreement') { break }
    }
  }
  Start-Sleep 4
}
"recorded $(Recorded) in $(Folder)"
"window: $(WaitForWindow 20)"
Shot x1-open
$projects = "$([Environment]::GetFolderPath('MyDocuments'))\NexMap"
Press 'Skip'; Start-Sleep 4; Place
Get-ChildItem $projects | Out-Host
Click 25 55; Start-Sleep 3; Shot x2-library -Window; Note x2
Get-Process nexmap | Stop-Process; Start-Sleep 2
Copy-Item "$Dist\written\*.nexmap" ([Environment]::GetFolderPath('Desktop'))
$file = "$([Environment]::GetFolderPath('Desktop'))\Harbour office.nexmap"
cmd /c assoc .nexmap; cmd /c ftype NexMap.Project
Start-Process explorer.exe "`"$file`""
"window: $(WaitForWindow 20)"; Place
Shot x3-file; Note x3
Start-Process "$(Folder)nexmap.exe"; Start-Sleep 6
Get-Process nexmap | Format-Table Id, MainWindowTitle, StartTime | Out-Host
Shot x4-second; Note x4
Get-Process nexmap | Sort-Object StartTime -Descending | Select-Object -First 1 | Stop-Process
Start-Sleep 2
[void][Desk]::SetForegroundWindow((App).MainWindowHandle); Start-Sleep 1
Keys '{F1}'; Shot x5-help -Window; Keys '{ESC}'
Keys '^k'; Start-Sleep 1; Shot x6-palette -Window; Keys '{ESC}'
Click 770 400 -Right; Shot x7-menu -Window; Keys '{ESC}'
Keys '^n'; Start-Sleep 1; Shot x8-new -Window; Note x8; Keys '{ESC}'
Keys '^,'; Start-Sleep 1; Shot x9-settings -Window; Note x9; Keys '{ESC}'
Keys '{F11}'; Start-Sleep 2; Shot x10-full; Keys '{F11}'; Start-Sleep 1
Press 'Export'; Start-Sleep 2; Shot x11-export -Window; Note x11; Keys '{ESC}'
Keys '^o'; Start-Sleep 3; Shot x12-open; Keys '{ESC}'
Press 'Maximize'; Start-Sleep 2; Shot x13-max; Note x13
[void](Press 'Restore'); Start-Sleep 1; Shot x14-restored
Keys '%{F4}'; Start-Sleep 3
"after Alt+F4: $(@(Get-Process nexmap -ErrorAction SilentlyContinue).Count)"
