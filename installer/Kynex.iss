#ifndef MyAppVersion
  #define MyAppVersion "0.8.0"
#endif

#ifndef StagingDir
  #define StagingDir "..\target\release"
#endif

#ifndef OutputDir
  #define OutputDir "..\dist_zips"
#endif

[Setup]
AppId={{8E6A7C1D-4F2B-4B9E-9A10-5C7D3E8F21A4}
AppName=Kynex
AppVersion={#MyAppVersion}
AppPublisher=Kur-Dev
DefaultDirName={autopf}\Kynex
DefaultGroupName=Kynex
AllowNoIcons=yes
OutputDir={#OutputDir}
OutputBaseFilename=Kynex.Desktop_{#MyAppVersion}_x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayIcon={app}\Kynex.exe
ChangesAssociations=yes

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "fileassoc"; Description: "Asociar formatos de video (.mp4, .mkv, .mov, .avi, .webm, .wmv) con Kynex"; GroupDescription: "IntegraciÃ³n con Windows:"; Flags: checkedonce
Name: "contextmenu"; Description: "Agregar 'Abrir con Kynex' en archivos y carpetas"; GroupDescription: "IntegraciÃ³n con Windows:"; Flags: checkedonce

[Files]
Source: "{#StagingDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Kynex"; Filename: "{app}\Kynex.exe"
Name: "{group}\{cm:UninstallProgram,Kynex}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\Kynex"; Filename: "{app}\Kynex.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Classes\Kynex.MediaFile"; ValueType: string; ValueName: ""; ValueData: "Archivo multimedia de Kynex"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Kynex.MediaFile\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\Kynex.exe,0"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\Kynex.MediaFile\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Kynex.exe"" ""%1"""; Flags: uninsdeletekey; Tasks: fileassoc

Root: HKCU; Subkey: "Software\Classes\.mp4\OpenWithProgids"; ValueType: string; ValueName: "Kynex.MediaFile"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.mkv\OpenWithProgids"; ValueType: string; ValueName: "Kynex.MediaFile"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.mov\OpenWithProgids"; ValueType: string; ValueName: "Kynex.MediaFile"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.avi\OpenWithProgids"; ValueType: string; ValueName: "Kynex.MediaFile"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.webm\OpenWithProgids"; ValueType: string; ValueName: "Kynex.MediaFile"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.wmv\OpenWithProgids"; ValueType: string; ValueName: "Kynex.MediaFile"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc

Root: HKCU; Subkey: "Software\Classes\*\shell\OpenWithKynex"; ValueType: string; ValueName: ""; ValueData: "Abrir con Kynex"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\*\shell\OpenWithKynex\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Kynex.exe"" ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\OpenWithKynex"; ValueType: string; ValueName: ""; ValueData: "Abrir carpeta con Kynex"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\Directory\shell\OpenWithKynex\command"; ValueType: string; ValueName: ""; ValueData: """{app}\Kynex.exe"" ""%1"""; Flags: uninsdeletekey; Tasks: contextmenu

[Run]
Filename: "{app}\Kynex.exe"; Description: "{cm:LaunchProgram,Kynex}"; Flags: nowait postinstall skipifsilent