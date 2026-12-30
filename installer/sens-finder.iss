; Built by the release workflow: ISCC /DVersion=1.0.0 installer\sens-finder.iss
#ifndef Version
  #define Version "0.0.0"
#endif

[Setup]
AppId={{8C0B7D0A-5E7B-4E0C-9B1E-3A6B5B2F9D41}
AppName=Sens Finder
AppVersion={#Version}
AppPublisher=Satcomx00-x00
AppPublisherURL=https://github.com/Satcomx00-x00/sens-finder
DefaultDirName={autopf}\Sens Finder
DefaultGroupName=Sens Finder
PrivilegesRequired=lowest
LicenseFile=..\LICENSE
SetupIconFile=..\assets\icon.ico
UninstallDisplayIcon={app}\sens-finder.exe
OutputDir=..\dist
OutputBaseFilename=sens-finder-{#Version}-setup
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "french"; MessagesFile: "compiler:Languages\French.isl"
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked

[Files]
Source: "..\target\release\sens-finder.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"
Source: "..\PRIVACY.md"; DestDir: "{app}"
Source: "..\THIRD_PARTY.md"; DestDir: "{app}"

[Icons]
Name: "{group}\Sens Finder"; Filename: "{app}\sens-finder.exe"
Name: "{autodesktop}\Sens Finder"; Filename: "{app}\sens-finder.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\sens-finder.exe"; Description: "{cm:LaunchProgram,Sens Finder}"; Flags: nowait postinstall skipifsilent
; mise à jour silencieuse lancée par l'application : la relancer
Filename: "{app}\sens-finder.exe"; Parameters: "--updated"; Flags: nowait; Check: Relaunch

[Code]
function Relaunch: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;
