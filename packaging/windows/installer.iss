#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif

[Setup]
AppId={{7D59C4B4-5E6E-4D1B-9F70-2D9E5C1B6D12}
AppName=Grab Pinterest
AppVersion={#MyAppVersion}
AppVerName=Grab Pinterest {#MyAppVersion}
AppPublisher=madcake
AppPublisherURL=https://github.com/madcake/g-pin
AppSupportURL=https://github.com/madcake/g-pin
DefaultDirName={localappdata}\Programs\Grab Pinterest
DefaultGroupName=Grab Pinterest
AllowNoIcons=yes
PrivilegesRequired=lowest
OutputDir=..\..\dist
OutputBaseFilename=grab-pinterest-windows-x86_64-setup
SetupIconFile=..\..\assets\app_icon.ico
UninstallDisplayIcon={app}\grab-pinterest.exe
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
Source: "..\..\target\x86_64-pc-windows-msvc\release\grab-pinterest.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\Grab Pinterest"; Filename: "{app}\grab-pinterest.exe"; IconFilename: "{app}\grab-pinterest.exe"
Name: "{group}\{cm:UninstallProgram,Grab Pinterest}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Grab Pinterest"; Filename: "{app}\grab-pinterest.exe"; Tasks: desktopicon; IconFilename: "{app}\grab-pinterest.exe"

[Run]
Filename: "{app}\grab-pinterest.exe"; Description: "{cm:LaunchProgram,Grab Pinterest}"; Flags: nowait postinstall skipifsilent
