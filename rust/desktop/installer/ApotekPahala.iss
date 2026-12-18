#define MyAppName "Apotek Pahala"
#define MyAppVersion "1.0.0"
#define MyAppExeName "apotek-desktop.exe"

[Setup]
AppId={{7E3B9A52-1C48-4D6E-9B07-3A5C82E91F04}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppPublisher=Apotek Pahala
DefaultDirName={localappdata}\ApotekPahalaRust
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist
OutputBaseFilename=ApotekPahala-Setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
UninstallDisplayName=Apotek Pahala

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Buat ikon di Desktop"; GroupDescription: "Ikon tambahan:"; Flags: checkedonce

[Files]
Source: "..\package\ApotekPahala\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs; Excludes: "storage\apotek_pahala.db"
Source: "..\package\ApotekPahala\storage\apotek_pahala.db"; DestDir: "{app}\storage"; Flags: ignoreversion uninsneveruninstall

[Icons]
Name: "{autoprograms}\Apotek Pahala"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; Comment: "Apotek Pahala - Pharmacy Intelligence"
Name: "{autodesktop}\Apotek Pahala"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; Comment: "Apotek Pahala - Pharmacy Intelligence"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "Jalankan Apotek Pahala sekarang"; Flags: nowait postinstall skipifsilent
