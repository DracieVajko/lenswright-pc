; Lenswright for Windows - Inno Setup script
; Build:  iscc /DAppVersion=0.9.2 windows\lenswright.iss
; Payload: rust\target\release\lenswright.exe (standalone, no DLLs needed)

#define AppName "Lenswright"
#ifndef AppVersion
  #define AppVersion "0.9.2"
#endif
#define AppPublisher "DracieVajko"
#define AppExe "lenswright.exe"
; The repo root is one level above this script's folder.
#define RepoRoot SourcePath + ".."
#define ReleaseExe RepoRoot + "\rust\target\release\lenswright.exe"
#define IconFile RepoRoot + "\assets\icon\lenswright.ico"

[Setup]
AppId={{7C2E5A44-9B1D-4B8E-A6F3-2D9C4E1B8A57}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
OutputDir={#RepoRoot}\dist
OutputBaseFilename=Lenswright-{#AppVersion}-windows-x64-setup
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\{#AppExe}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
; The server writes outputs/models next to the user's data dir, so no
; admin rights are required for a per-user install.

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"
Name: "startupicon"; Description: "Start Lenswright at login (minimized)"; GroupDescription: "Startup:"; Flags: unchecked

[Files]
Source: {#ReleaseExe}; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion
Source: {#IconFile}; DestDir: "{app}"; DestName: "lenswright.ico"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\lenswright.ico"
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\lenswright.ico"; Tasks: desktopicon

[Registry]
; Login autostart (HKCU, per-user) - the app itself manages this too via
; Settings, but the installer option is friendlier on first install.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Lenswright"; ValueData: """{app}\{#AppExe}"" --minimized"; Flags: uninsdeletevalue; Tasks: startupicon

[Run]
Filename: "{app}\{#AppExe}"; Description: "Launch {#AppName}"; Flags: nowait postinstall skipifsilent

[UninstallRun]
; Stop a running instance before removing files (best effort).
Filename: "{sys}\taskkill.exe"; Parameters: "/IM {#AppExe} /F"; Flags: runhidden; RunOnceId: "stopLenswright"

[UninstallDelete]
Type: filesandordirs; Name: "{app}"