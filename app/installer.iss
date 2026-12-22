; The installer. Build it with: node tools/app.js --installer
; A test edition has its own name and ID, so it leaves the real one alone:
; ISCC /DTest /DBuilt=target\debug\Desktop-Companion.exe installer.iss
#ifdef Test
  #define Name "Desktop Companion Test"
  #define ID "{{0B1D6A0E-52B4-4E0B-8C1E-7E57C0A4D1F2}"
#else
  #define Name "Desktop Companion"
  ; Never change the ID: it is how an update finds the version before it.
  #define ID "{{6C0E3B52-7D0A-4B7E-9A53-2F1D8C64E0B7}"
#endif
#define Exe "Desktop Companion.exe"
#ifndef Built
  #define Built "target\release\Desktop-Companion.exe"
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

[Registry]
; The same entry as the switch under General in the app.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "{#Name}"; ValueData: """{app}\{#Exe}"" --background"; Tasks: login

[Run]
Filename: "{app}\{#Exe}"; Description: "Open {#Name}"; Flags: nowait postinstall skipifsilent
; After an update from inside the app.
Filename: "{app}\{#Exe}"; Flags: nowait; Check: Reopen

[Code]
const
  Run = 'Software\Microsoft\Windows\CurrentVersion\Run';
  WebView = 'Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}';

var
  Fresh, Known: Boolean;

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

procedure CloseApp;
var
  Code: Integer;
begin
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
