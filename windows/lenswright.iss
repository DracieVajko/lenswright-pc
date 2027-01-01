; Lenswright for Windows - Inno Setup script
;
; Build:  scripts\release.sh (builds the programs first), or by hand:
;         iscc /DAppVersion=0.9.8 windows\lenswright.iss
; Payload: lenswright.exe (desktop app) and lw-native.exe (server without a
;          window, also the optional background service).
;
; A first install is for all users: Program Files, the shared Start menu and
; one entry in Settings > Apps. A copy that was installed for one user only
; (0.9.2) is upgraded where it is, so there is never a second entry.
; Models, outputs and settings live in %APPDATA%\Lenswright and are never
; touched here.

#define AppName "Lenswright"
#ifndef AppVersion
  #define AppVersion "0.9.8"
#endif
#define AppPublisher "DracieVajko"
#define AppPublisherURL "https://github.com/DracieVajko/lenswright-pc"
#define AppExe "lenswright.exe"
#define NativeExe "lw-native.exe"
; The repo root is one level above this script's folder.
#define RepoRoot SourcePath + ".."
#ifndef ReleaseDir
  #define ReleaseDir RepoRoot + "\rust\target\release"
#endif
#ifndef OutDir
  #define OutDir RepoRoot + "\dist"
#endif
#define IconFile RepoRoot + "\assets\icon\lenswright.ico"

[Setup]
AppId={{7C2E5A44-9B1D-4B8E-A6F3-2D9C4E1B8A57}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppPublisherURL}
AppSupportURL={#AppPublisherURL}/issues
AppUpdatesURL={#AppPublisherURL}/releases
VersionInfoVersion={#AppVersion}
UninstallDisplayName={#AppName}
UninstallDisplayIcon={app}\{#AppExe}
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
DisableProgramGroupPage=yes
LicenseFile={#RepoRoot}\LICENSE
OutputDir={#OutDir}
OutputBaseFilename=Lenswright-{#AppVersion}-windows-x64-setup
SetupIconFile={#IconFile}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; All users by default. "dialog" is what lets Setup keep the mode of an
; existing copy instead of installing a second one next to it.
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog
UsePreviousPrivileges=yes
; The app hides to the tray when asked to close, so an update has to insist.
CloseApplications=force
RestartApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "slovak"; MessagesFile: "compiler:Languages\Slovak.isl"

[CustomMessages]
english.DesktopIcon=Create a desktop shortcut
slovak.DesktopIcon=Vytvoriť odkaz na ploche
english.Shortcuts=Shortcuts:
slovak.Shortcuts=Odkazy:
english.AutoStart=Start Lenswright when I sign in (hidden in the tray)
slovak.AutoStart=Spustiť Lenswright po prihlásení (skrytý na paneli úloh)
english.Startup=Startup:
slovak.Startup=Spúšťanie:
english.Service=Also run the server when nobody is signed in (Windows service)
slovak.Service=Spúšťať server aj bez prihláseného používateľa (služba Windows)
english.Background=Background server, for advanced use:
slovak.Background=Server na pozadí, pre pokročilých:
english.Uninstall=Uninstall Lenswright
slovak.Uninstall=Odinštalovať Lenswright
english.Launch=Start Lenswright
slovak.Launch=Spustiť Lenswright

[Tasks]
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; GroupDescription: "{cm:Shortcuts}"; Flags: unchecked
Name: "startupicon"; Description: "{cm:AutoStart}"; GroupDescription: "{cm:Startup}"; Flags: unchecked
Name: "serviceicon"; Description: "{cm:Service}"; GroupDescription: "{cm:Background}"; Flags: unchecked; Check: IsAdminInstallMode

[Files]
Source: "{#ReleaseDir}\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#ReleaseDir}\{#NativeExe}"; DestDir: "{app}"; Flags: ignoreversion
; Agent CLI and MCP server: lw.exe agent doctor|setup|providers|integrate|mcp
Source: "{#ReleaseDir}\lw.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#IconFile}"; DestDir: "{app}"; DestName: "lenswright.ico"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
; No parameters on purpose: the entry opens the window. --minimized is only
; for the sign-in entry. The app adopts this entry instead of adding another.
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\lenswright.ico"
Name: "{group}\{cm:Uninstall}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; IconFilename: "{app}\lenswright.ico"; Tasks: desktopicon

[InstallDelete]
; Names used by 0.9.2, before the uninstall entry was translated.
Type: files; Name: "{group}\Uninstall {#AppName}.lnk"

[Registry]
; The same per-user entry the app manages in Settings > Startup.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Lenswright"; ValueData: """{app}\{#AppExe}"" --minimized"; Tasks: startupicon
; Removed on uninstall also when the app itself created it.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Lenswright"; Flags: uninsdeletevalue dontcreatekey
; "lenswright" in Search and in the Run dialog.
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AppExe}"; ValueType: string; ValueData: "{app}\{#AppExe}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#AppExe}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"; Flags: uninsdeletekey

[Run]
Filename: "{app}\{#NativeExe}"; Parameters: "--install-service"; Flags: runhidden; Tasks: serviceicon
; Started as the signed-in user, never with the installer's admin rights.
Filename: "{app}\{#AppExe}"; Description: "{cm:Launch}"; Flags: nowait postinstall skipifsilent runasoriginaluser
; An update started from the app is silent; open the new version afterwards.
Filename: "{app}\{#AppExe}"; Flags: nowait runasoriginaluser; Check: StartedByUpdate

[UninstallRun]
Filename: "{app}\{#NativeExe}"; Parameters: "--uninstall-service"; Flags: runhidden; RunOnceId: "removeLenswrightService"; Check: IsAdminInstallMode
Filename: "{sys}\taskkill.exe"; Parameters: "/IM {#AppExe} /F"; Flags: runhidden; RunOnceId: "stopLenswright"
Filename: "{sys}\taskkill.exe"; Parameters: "/IM {#NativeExe} /F"; Flags: runhidden; RunOnceId: "stopLenswrightNative"

[UninstallDelete]
; Only when empty: people keep a "models" folder next to the program.
Type: dirifempty; Name: "{app}"

[Code]
var
  ServiceWasRunning: Boolean;

function StartedByUpdate: Boolean;
begin
  Result := ExpandConstant('{param:LWUPDATE|0}') = '1';
end;

{ The background service locks lw-native.exe. Stop it for the upgrade. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Result := '';
  if IsAdminInstallMode then
  begin
    ServiceWasRunning :=
      Exec(ExpandConstant('{sys}\net.exe'), 'stop Lenswright', '', SW_HIDE,
        ewWaitUntilTerminated, Code) and (Code = 0);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Code: Integer;
begin
  if (CurStep = ssPostInstall) and ServiceWasRunning then
    Exec(ExpandConstant('{sys}\net.exe'), 'start Lenswright', '', SW_HIDE,
      ewWaitUntilTerminated, Code);
end;
