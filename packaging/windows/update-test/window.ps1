. "$PSScriptRoot\common.ps1"
"screen: $([Desk]::Screen(1920,1080))"
[System.Windows.Forms.Screen]::AllScreens | Out-Host
whoami /groups | Select-String 'Mandatory|Admin' | Out-Host
$setup = "$Dist\nexmap-$From-windows-x86_64-setup.exe"
Shot 0-desktop
$took = Measure-Command { $script:p = Start-Process $setup '/CURRENTUSER', '/VERYSILENT', '/NORESTART', "/LOG=$Out\setup.log" -PassThru -Wait }
"setup $($p.ExitCode) $took"
"recorded $(Recorded) in $(Folder)"
Get-ChildItem (Folder) | Out-Host
$exe = "$(Folder)nexmap.exe"
Start-Process $exe
"window: $(WaitForWindow)"
Get-Process nexmap | Out-Host
Get-WinEvent -LogName Application -MaxEvents 15 | Format-Table -Wrap TimeCreated, ProviderName, Message | Out-Host
Shot 1-open
if (App) {
  "dpi $([Desk]::GetDpiForWindow((App).MainWindowHandle))"
  Tell | Out-Host
  Place
  Shot 2-placed -Window
  Press 'Skip'
  Start-Sleep 5
  Shot 3-skipped -Window
  Tell | Out-Host
}
