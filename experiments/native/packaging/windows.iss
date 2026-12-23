[Setup]
AppId=WitchNotion.Desktop
AppName=WitchNotion
AppVersion={#Version}
AppPublisher=WitchNotion
AppPublisherURL=https://github.com/witchscottishfoldcat/WitchNotion
AppUpdatesURL=https://github.com/witchscottishfoldcat/WitchNotion/releases/latest
VersionInfoVersion={#Version}.0
DefaultDirName={localappdata}\Programs\WitchNotion
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
DisableProgramGroupPage=yes
DisableDirPage=yes
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
SetupIconFile=..\artwork\WitchNotion.ico
UninstallDisplayIcon={app}\WitchNotion.ico
OutputBaseFilename=WitchNotion-{#Version}-Windows-x64-Setup
CloseApplications=yes
RestartApplications=no

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{userprograms}\WitchNotion"; Filename: "{app}\bin\WitchNotion.exe"; IconFilename: "{app}\WitchNotion.ico"
Name: "{userdesktop}\WitchNotion"; Filename: "{app}\bin\WitchNotion.exe"; IconFilename: "{app}\WitchNotion.ico"; Tasks: desktopicon

[Run]
Filename: "{app}\bin\WitchNotion.exe"; Description: "Start WitchNotion"; Flags: nowait postinstall skipifsilent
