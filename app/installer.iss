; The installer. Build it with: node tools/app.js --installer
; A test edition has its own name and ID, so it leaves the real one alone:
; ISCC /DTest /DBuilt=target\debug\Grodd.exe installer.iss
#ifdef Test
  #define Name "Grodd Test"
  #define Old "Desktop Companion Test"
  #define ID "{{0B1D6A0E-52B4-4E0B-8C1E-7E57C0A4D1F2}"
#else
  #define Name "Grodd"
  ; What it was called up to version 1.6.0.
  #define Old "Desktop Companion"
  ; Never change the ID: it is how an update finds the version before it.
  #define ID "{{6C0E3B52-7D0A-4B7E-9A53-2F1D8C64E0B7}"
#endif
#define Exe "Grodd.exe"
#define OldExe "Desktop Companion.exe"
#ifndef Built
  #define Built "target\release\Grodd.exe"
#endif
#define Web "https://github.com/groadydev/desktop-companion"

[Setup]
AppId={#ID}
AppName={#Name}
AppVersion={#GetVersionNumbersString(Built)}
AppVerName={#Name}
AppPublisher=groadydev
AppPublisherURL={#Web}
AppSupportURL={#Web}/issues
VersionInfoVersion={#GetVersionNumbersString(Built)}
; Only for this user, so Windows asks for no administrator password.
PrivilegesRequired=lowest
DefaultDirName={autopf}\{#Name}
DisableProgramGroupPage=yes
DisableDirPage=auto
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
WizardStyle=modern dynamic
SetupIconFile=..\images\icon.ico
WizardSmallImageFile=..\images\icon.png
WizardSmallImageFileDynamicDark=..\images\icon.png
UninstallDisplayIcon={app}\{#Exe}
; The app is closed below, by asking it.
CloseApplications=no
Compression=lzma2/max
SolidCompression=yes
OutputDir=..
OutputBaseFilename={#Name} Setup

[Tasks]
Name: login; Description: "Start with Windows"; Check: IsNew
Name: desktop; Description: "Put a shortcut on the desktop"; Flags: unchecked; Check: IsNew

[Files]
Source: "{#Built}"; DestDir: "{app}"; DestName: "{#Exe}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#Name}"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Exe}"; Tasks: desktop
Name: "{autodesktop}\{#Name}"; Filename: "{app}\{#Exe}"; Check: HadDesktop

[Registry]
; The same entry as the switch under General in the app.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#Name}"; ValueData: """{app}\{#Exe}"" --background"; Tasks: login
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#Name}"; ValueData: """{app}\{#Exe}"" --background"; Check: HadLogin

[Run]
Filename: "{app}\{#Exe}"; Description: "Open {#Name}"; Flags: nowait postinstall skipifsilent
; After an update from inside the app.
Filename: "{app}\{#Exe}"; Flags: nowait; Check: Reopen

[Code]
const
  Run = 'Software\Microsoft\Windows\CurrentVersion\Run';
  WebView = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

var
  Fresh, Known, OldLogin, OldDesktop: Boolean;
  OldApp: String;

{ Is this the first install, not an update? An update keeps the choices made before. }
function IsNew: Boolean;
begin
  if not Known then begin
    Fresh := not RegKeyExists(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{#StringChange(SetupSetting("AppId"), "{{", "{")}_is1');
    Known := True;
  end;
  Result := Fresh;
end;

function Reopen: Boolean;
begin
  Result := ExpandConstant('{param:REOPEN|0}') = '1';
end;

{ From before it was called Grodd: the folder moves along, and so do the shortcuts. }
function HadLogin: Boolean;
begin
  Result := OldLogin;
end;

function HadDesktop: Boolean;
begin
  Result := OldDesktop;
end;

procedure InitializeWizard;
var
  Folder, Command: String;
begin
  Folder := RemoveBackslashUnlessRoot(WizardForm.DirEdit.Text);
  { Windows may have lost track of it. Then it is looked for in the usual place. }
  if (CompareText(Folder, ExpandConstant('{autopf}\{#Name}')) = 0) and not DirExists(Folder) then
    Folder := ExpandConstant('{autopf}\{#Old}');
  if (CompareText(ExtractFileName(Folder), '{#Old}') <> 0) or not FileExists(Folder + '\{#OldExe}') then
    Exit;
  OldApp := Folder;
  OldLogin := RegQueryStringValue(HKCU, Run, '{#Old}', Command) and (Pos(Lowercase(OldApp + '\'), Lowercase(Command)) > 0);
  OldDesktop := FileExists(ExpandConstant('{autodesktop}\{#Old}.lnk'));
  WizardForm.DirEdit.Text := ExtractFilePath(OldApp) + '{#Name}';
end;

procedure RemoveOldApp;
begin
  if (OldApp = '') or (CompareText(OldApp, ExpandConstant('{app}')) = 0) or not FileExists(ExpandConstant('{app}\{#Exe}')) then
    Exit;
  if OldLogin then
    RegDeleteValue(HKCU, Run, '{#Old}');
  DeleteFile(ExpandConstant('{autoprograms}\{#Old}.lnk'));
  DeleteFile(ExpandConstant('{autodesktop}\{#Old}.lnk'));
  { Only what the installer put there. }
  DeleteFile(OldApp + '\{#OldExe}');
  DeleteFile(OldApp + '\unins000.exe');
  DeleteFile(OldApp + '\unins000.dat');
  RemoveDir(OldApp);
end;

procedure CloseApp;
var
  Code: Integer;
begin
  if (OldApp <> '') and FileExists(OldApp + '\{#OldExe}') then
    Exec(OldApp + '\{#OldExe}', '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  if FileExists(ExpandConstant('{app}\{#Exe}')) then
    Exec(ExpandConstant('{app}\{#Exe}'), '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseApp;
  Result := '';
end;

function HasWebView: Boolean;
var
  Version: String;
begin
  Result := (RegQueryStringValue(HKLM32, 'SOFTWARE\' + WebView, 'pv', Version) or RegQueryStringValue(HKCU, 'Software\' + WebView, 'pv', Version))
    and (Version <> '') and (Version <> '0.0.0.0');
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Code: Integer;
begin
  if Step = ssPostInstall then
    RemoveOldApp;
  if (Step = ssPostInstall) and not HasWebView then
    if SuppressibleMsgBox('{#Name} needs Microsoft Edge WebView2 to draw its window, and this PC does not have it.' + #13#10#13#10 + 'Open Microsoft''s download page?', mbConfirmation, MB_YESNO, IDNO) = IDYES then
      ShellExec('open', 'https://developer.microsoft.com/microsoft-edge/webview2/', '', '', SW_SHOWNORMAL, ewNoWait, Code);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Command: String;
begin
  if Step = usUninstall then begin
    CloseApp;
    { Only if it starts this copy. }
    if RegQueryStringValue(HKCU, Run, '{#Name}', Command) and (Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Command)) > 0) then
      RegDeleteValue(HKCU, Run, '{#Name}');
  end;
  if (Step = usPostUninstall) and DirExists(ExpandConstant('{localappdata}\{#Name}')) then
    if SuppressibleMsgBox('Delete your settings too?', mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(ExpandConstant('{localappdata}\{#Name}'), True, True, True);
end;
