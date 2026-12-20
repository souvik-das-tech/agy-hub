[Setup]
AppId={{7B1E4C52-3A9D-4F6B-8E21-A9C0DE000001}
AppName=Agy Hub
AppVersion=1.1
AppPublisher=Agy Hub
DefaultDirName={localappdata}\Programs\Agy Hub
DefaultGroupName=Agy Hub
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=AgyHub-Setup
SetupIconFile=agy.ico
UninstallDisplayIcon={app}\AgyHub.exe
Compression=lzma2
SolidCompression=yes
DisableProgramGroupPage=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; Flags: checkedonce

[Files]
Source: "AgyHub.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "WebView2Loader.dll"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Agy Hub"; Filename: "{app}\AgyHub.exe"
Name: "{autodesktop}\Agy Hub"; Filename: "{app}\AgyHub.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\AgyHub.exe"; Description: "Launch Agy Hub"; Flags: nowait postinstall skipifsilent
