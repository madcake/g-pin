#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif

[Setup]
AppId={{7D59C4B4-5E6E-4D1B-9F70-2D9E5C1B6D12}
AppName=gPin
AppVersion={#MyAppVersion}
AppVerName=gPin {#MyAppVersion}
AppPublisher=madcake
AppPublisherURL=https://github.com/madcake/g-pin
AppSupportURL=https://github.com/madcake/g-pin
DefaultDirName={localappdata}\Programs\gPin
DefaultGroupName=gPin
AllowNoIcons=yes
PrivilegesRequired=lowest
OutputDir=..\..\dist
OutputBaseFilename=gpin-windows-x86_64-setup
SetupIconFile=..\..\assets\app_icon.ico
UninstallDisplayIcon={app}\gpin.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\..\target\x86_64-pc-windows-msvc\release\gpin.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\gPin"; Filename: "{app}\gpin.exe"; IconFilename: "{app}\gpin.exe"
Name: "{group}\{cm:UninstallProgram,gPin}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\gPin"; Filename: "{app}\gpin.exe"; Tasks: desktopicon; IconFilename: "{app}\gpin.exe"

[Run]
Filename: "{app}\gpin.exe"; Description: "{cm:LaunchProgram,gPin}"; Flags: nowait postinstall skipifsilent
