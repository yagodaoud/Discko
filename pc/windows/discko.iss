; Windows installer: for this person only, without asking for an administrator password.
#ifndef Version
  #define Version "0.0.0"
#endif
[Setup]
AppId={{6E0B3B52-5D0E-4C53-9B62-D15CC0D15CC0}
AppName=Discko
AppVersion={#Version}
AppVerName=Discko {#Version}
AppPublisher=Discko
AppPublisherURL=https://github.com/yagodaoud/Discko
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Discko
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
OutputBaseFilename=Discko-Windows-Setup
OutputDir=..\target\packages
SetupIconFile=..\app\resources\discko.ico
UninstallDisplayIcon={app}\discko.exe
UninstallDisplayName=Discko
WizardStyle=modern
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
ChangesAssociations=yes

[Languages]
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"

[Files]
Source: "..\target\release\discko.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"

[Icons]
Name: "{autoprograms}\Discko"; Filename: "{app}\discko.exe"
Name: "{autodesktop}\Discko"; Filename: "{app}\discko.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\.disckotheme"; ValueType: string; ValueName: ""; ValueData: "Discko.Theme"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\Discko.Theme"; ValueType: string; ValueName: ""; ValueData: "Discko Theme"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Discko.Theme\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\discko.exe,0"
Root: HKCU; Subkey: "Software\Classes\Discko.Theme\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\discko.exe"" ""%1"""

[Run]
Filename: "{app}\discko.exe"; Description: "{cm:LaunchProgram,Discko}"; Flags: nowait postinstall skipifsilent
; Discko itself called the installer to update: open it again at the end ("abrir" means "open"; released versions send it)
Filename: "{app}\discko.exe"; Flags: nowait; Check: Updating

[UninstallDelete]
; only what can be downloaded again; preferences and recents stay for a reinstall
Type: filesandordirs; Name: "{localappdata}\Discko"

[Code]
function Updating: Boolean;
begin
  Result := ExpandConstant('{param:abrir|0}') = '1';
end;
