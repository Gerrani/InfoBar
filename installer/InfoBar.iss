; InfoBar installer (Inno Setup 6). Build: powershell -ExecutionPolicy Bypass -File .\installer\build.ps1
; Installs for the current user only (no admin) into %LOCALAPPDATA%\Programs\InfoBar,
; the same place install.ps1 uses, so both ways of installing update each other.

#define AppName "InfoBar"
#ifndef AppVer
  #define AppVer "1.0.0"
#endif

[Setup]
AppId={{8F3C2A71-5B4E-4C1D-9A62-3E7F0B9D4C11}
AppName={#AppName}
AppVersion={#AppVer}
AppVerName={#AppName} {#AppVer}
AppPublisher={#AppName}
DefaultDirName={localappdata}\Programs\InfoBar
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19041
OutputDir=..\dist
OutputBaseFilename=InfoBar-Setup-{#AppVer}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
LicenseFile=..\LICENSE
UninstallDisplayIcon={app}\infobar.exe
UninstallDisplayName={#AppName}
CloseApplications=no

[Tasks]
Name: "startup"; Description: "Start InfoBar with Windows"; GroupDescription: "Options:"
Name: "desktopicon"; Description: "Desktop shortcut"; GroupDescription: "Options:"; Flags: unchecked
Name: "sensors"; Description: "Real temperatures, CPU power and voltage (Intel PCs only). Asks for admin once and installs the signed PawnIO driver."; GroupDescription: "Optional:"; Flags: unchecked

[Files]
Source: "..\target\pkg\release\infobar.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\pkg\release\infobar-sensors.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\install-sensors.ps1"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\InfoBar"; Filename: "{app}\infobar.exe"
Name: "{autoprograms}\InfoBar settings"; Filename: "{app}\infobar.exe"; Parameters: "--settings"
Name: "{autodesktop}\InfoBar"; Filename: "{app}\infobar.exe"; Tasks: desktopicon

[Registry]
; same value InfoBar's own "Start with Windows" switch uses
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "InfoBar"; ValueData: """{app}\infobar.exe"""; Flags: uninsdeletevalue; Tasks: startup

[Run]
Filename: "powershell.exe"; Parameters: "-NoProfile -ExecutionPolicy Bypass -File ""{app}\install-sensors.ps1"" -Helper ""{app}\infobar-sensors.exe"""; StatusMsg: "Setting up temperature sensors (Windows will ask for admin)..."; Flags: runhidden waituntilterminated; Tasks: sensors
Filename: "{app}\infobar.exe"; Description: "Start InfoBar now"; Flags: nowait postinstall

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/IM infobar.exe /F"; Flags: runhidden; RunOnceId: "StopInfoBar"

[Code]
// Close a running InfoBar so its exe can be replaced.
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM infobar.exe /F', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(400);
  Result := '';
end;

// The sensor helper lives in Program Files (admin). Offer to remove it too.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Code: Integer;
begin
  if (CurUninstallStep = usUninstall) and (not UninstallSilent) and
     FileExists(ExpandConstant('{commonpf64}\InfoBar\infobar-sensors.exe')) then
  begin
    if MsgBox('Also remove the temperature sensor helper? Windows will ask for admin. ' +
              '(The PawnIO driver stays; remove it in Settings > Apps if you want.)',
              mbConfirmation, MB_YESNO) = IDYES then
      Exec('powershell.exe', '-NoProfile -ExecutionPolicy Bypass -File "' + ExpandConstant('{app}\install-sensors.ps1') + '" -Remove',
           '', SW_HIDE, ewWaitUntilTerminated, Code);
  end;
end;
