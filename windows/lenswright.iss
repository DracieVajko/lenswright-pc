; Lenswright for Windows - Inno Setup script (full system installer)
;
; Build:  iscc /DAppVersion=0.9.2 windows\lenswright.iss
;         (or run scripts\release.sh on Windows, which builds first)
; Payload: rust\target\release\lenswright.exe  (desktop app, standalone)
;          rust\target\release\lw-native.exe   (headless server / service)
;
; This is a SYSTEM-WIDE install: Program Files, all-users Start Menu (so
; Windows search finds "Lenswright" for every user), an uninstall entry in
; Settings > Apps, and HKLM App Paths registration. The app's own data
; (models, outputs, settings) stays per-user under %APPDATA%\Lenswright,
; managed by the app itself — the install dir is never written to.

#define AppName "Lenswright"
#ifndef AppVersion
  #define AppVersion "0.9.2"
#endif
#define AppPublisher "DracieVajko"
#define AppPublisherURL "https://github.com/DracieVajko/lenswright-pc"
#define AppExe "lenswright.exe"
#define NativeExe "lw-native.exe"
; The repo root is one level above this script's folder.
#define RepoRoot SourcePath + ".."
#define ReleaseExe RepoRoot + "\rust\target\release\lenswright.exe"
#define ReleaseNative RepoRoot + "\rust\target\release\lw-native.exe"
#define IconFile RepoRoot + "\assets\icon\lenswright.ico"

[Setup]
AppId={{7C2E5A44-9B1D-4B8E-A6F3-2D9C4E1B8A57}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppPublisherURL}
AppSupportURL={#AppPublisherURL}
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
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; System-wide install by definition: admin rights install into
; Program Files + the all-users Start Menu and register in Settings > Apps.
PrivilegesRequired=admin

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Shortcuts:"
Name: "startupicon"; Description: "Start Lenswright at login (minimized, tray)"; GroupDescription: "Startup:"; Flags: unchecked
Name: "serviceicon"; Description: "Install the Lenswright background service (24/7 server, starts at boot; do not combine with the desktop app's built-in server)"; GroupDescription: "Background server:"; Flags: unchecked

[Files]
Source: {#ReleaseExe}; DestDir: "{app}"; DestName: "{#AppExe}"; Flags: ignoreversion
Source: {#ReleaseNative}; DestDir: "{app}"; DestName: "{#NativeExe}"; Flags: ignoreversion
Source: {#IconFile}; DestDir: "{app}"; DestName: "lenswright.ico"; Flags: ignoreversion

[Icons]
; No Parameters on purpose: picking the entry in Windows search / the Start
; Menu opens the app window. --minimized is only for the login autostart
; entry below. The app detects this all-users entry at launch and adopts
; it instead of creating a duplicate per-user shortcut.
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\lenswright.ico"
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\lenswright.ico"; Tasks: desktopicon

[Registry]
; Login autostart for the installing user (HKCU) - the app itself manages
; this too via Settings > Startup, but the installer option is friendlier
; on first install.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Lenswright"; ValueData: """{app}\{#AppExe}"" --minimized"; Flags: uninsdeletevalue; Tasks: startupicon
; App Paths (system-wide): `lenswright` / `lenswright.exe` resolve by exe
; name in Windows search and the Run dialog, for every user. The app also
; refreshes a per-user App Paths entry on launch, so portable and
; cargo-built copies register too.
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AppExe}"; ValueType: string; ValueData: "{app}\{#AppExe}"; Flags: uninsdeletekey
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AppExe}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"; Flags: uninsdeletekey

[Run]
; Optional 24/7 background service (lw-native installs + starts it).
Filename: "{app}\{#NativeExe}"; Parameters: "--install-service"; Flags: runhidden; Tasks: serviceicon; Description: "Install Lenswright background service"
; Launch the app after install — as the original (non-elevated) user, so
; the app does not end up running elevated from the admin installer.
Filename: "{app}\{#AppExe}"; Description: "Launch {#AppName}"; Flags: nowait postinstall skipifsilent runasoriginaluser

[UninstallRun]
; Stop everything before removing files (best effort). Killing the
; binaries first also releases the service exe lock; the service's
; 30-second crash-restart delay leaves ample time to unregister it.
Filename: "{sys}\taskkill.exe"; Parameters: "/IM {#AppExe} /F"; Flags: runhidden; RunOnceId: "stopLenswright"
Filename: "{sys}\taskkill.exe"; Parameters: "/IM {#NativeExe} /F"; Flags: runhidden; RunOnceId: "stopLenswrightNative"
Filename: "{sys}\sc.exe"; Parameters: "stop Lenswright"; Flags: runhidden; RunOnceId: "stopLenswrightService"
Filename: "{app}\{#NativeExe}"; Parameters: "--uninstall-service"; Flags: runhidden; RunOnceId: "removeLenswrightService"

[UninstallDelete]
Type: filesandordirs; Name: "{app}"
