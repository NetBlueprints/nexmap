; Inno Setup: ISCC /DVersion=0.1.0 /DBinary=path\nexmap.exe /DOut=folder nexmap.iss
[Setup]
AppId={{6C1C1B0E-6F0B-4B7C-9B0D-0F6E6B2E51A7}
AppName=NexMap
AppVersion={#Version}
AppPublisher=NetBlueprints
AppPublisherURL=https://github.com/NetBlueprints/nexmap
DefaultDirName={autopf}\NexMap
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; What it draws with came with version 1803.
MinVersion=10.0.17134
LicenseFile=..\..\LICENSE
SetupIconFile=nexmap.ico
UninstallDisplayName=NexMap
UninstallDisplayIcon={app}\nexmap.exe
OutputDir={#Out}
OutputBaseFilename=nexmap-{#Version}-windows-x86_64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes

[Messages]
; The usual words, and what people fear for: what they have made.
ApplicationsFound=NexMap is open, and has to close for this. Setup can close it for you. Work you have not saved is kept, and is there again when you open the project.
ApplicationsFound2=NexMap is open, and has to close for this. Setup can close it for you, and open it again afterwards. Work you have not saved is kept, and is there again when you open the project.
CloseApplications=&Close NexMap
DontCloseApplications=&Do not close it
ConfirmUninstall=Remove %1 from this computer?%n%nYour projects, their versions, unsaved work and settings stay where they are.

[Tasks]
Name: desktopicon; Description: "Add a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#Binary}"; DestDir: "{app}"; DestName: "nexmap.exe"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"
Source: "..\..\crates\app\assets\fonts\OFL.txt"; DestDir: "{app}"; DestName: "Geist-OFL.txt"

[Icons]
Name: "{autoprograms}\NexMap"; Filename: "{app}\nexmap.exe"
Name: "{autodesktop}\NexMap"; Filename: "{app}\nexmap.exe"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\Classes\.nexmap"; ValueType: string; ValueData: "NexMap.Project"; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKA; Subkey: "Software\Classes\NexMap.Project"; ValueType: string; ValueData: "NexMap project"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\NexMap.Project\DefaultIcon"; ValueType: string; ValueData: "{app}\nexmap.exe,0"
Root: HKA; Subkey: "Software\Classes\NexMap.Project\shell\open\command"; ValueType: string; ValueData: """{app}\nexmap.exe"" ""%1"""

[UninstallDelete]
; Downloads of new versions. Projects, settings and everything else of the person's stay.
Type: filesandordirs; Name: "{userappdata}\nexmap\updates"

[Run]
Filename: "{app}\nexmap.exe"; Description: "Open NexMap"; Flags: nowait postinstall skipifsilent

[Code]
{ A running program cannot be deleted, and one that is still there cannot be removed again
  later, because Windows no longer lists it. }
function IsOpen(): Boolean;
var
  Name: String;
  Held: TFileStream;
  Tries: Integer;
begin
  Name := ExpandConstant('{app}\nexmap.exe');
  Result := FileExists(Name);
  Tries := 0;
  while Result and (Tries < 5) do begin
    try
      Held := TFileStream.Create(Name, fmOpenReadWrite or fmShareExclusive);
      Held.Free;
      Result := False;
    except
      { Something may only be looking at it for a moment. }
      Sleep(300);
    end;
    Tries := Tries + 1;
  end;
end;

function InitializeUninstall(): Boolean;
begin
  Result := True;
  while Result and IsOpen() do
    Result := SuppressibleMsgBox('NexMap is open. Close it, then choose Retry.', mbInformation,
      MB_RETRYCANCEL, IDCANCEL) = IDRETRY;
end;
