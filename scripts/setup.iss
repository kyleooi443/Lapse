; The Windows installer. Build it with Inno Setup 6 after the two programs:
;   iscc scripts\setup.iss
; It installs for one person, so it needs no administrator.

#define Programs "..\target\release"
#define Version GetVersionNumbersString(Programs + "\lapse-window.exe")

[Setup]
; Never change the id: it is how a new version finds the old one.
AppId={{4A5A08BE-2767-4ED6-B5CE-745C48E4D0D0}
AppName=Lapse
AppVersion={#Version}
AppPublisher=Lapse
AppPublisherURL=https://github.com/kyleooi443/Lapse
VersionInfoVersion={#Version}
PrivilegesRequired=lowest
DefaultDirName={autopf}\Lapse
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
WizardStyle=modern
SetupIconFile=..\brand\app-icon\Lapse.ico
UninstallDisplayIcon={app}\Lapse.exe
; The code below stops Lapse, because it may be busy with a file.
CloseApplications=no
OutputDir=..\package
OutputBaseFilename=Lapse-Setup

[Files]
Source: "{#Programs}\lapse-window.exe"; DestDir: "{app}"; DestName: "Lapse.exe"; Flags: ignoreversion
Source: "{#Programs}\lapse-agent.exe"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Lapse"; Filename: "{app}\Lapse.exe"

[Run]
Filename: "{app}\Lapse.exe"; Description: "Open Lapse"; Flags: nowait postinstall skipifsilent

[Code]
const
  CanSignal = 2;
  ReadAndWrite = 2;
  CloseWindow = 'Close the Lapse window, then try again.';
  AnswerFirst = 'Lapse is still busy. If it asks about a file, answer that first, then try again.';

var
  StartAgain: Boolean;

function OpenEvent(Access: Cardinal; Inherit: Integer; Name: String): Cardinal;
  external 'OpenEventW@kernel32.dll stdcall';
function SetEvent(Event: Cardinal): Integer;
  external 'SetEvent@kernel32.dll stdcall';
function CloseHandle(Handle: Cardinal): Integer;
  external 'CloseHandle@kernel32.dll stdcall';

function Agent: String;
begin
  Result := ExpandConstant('{app}\lapse-agent.exe');
end;

{ Whether Windows starts this copy of Lapse, and not one from a zip. }
function IsWatching: Boolean;
var
  Command: String;
begin
  Result := RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run',
    'dev.lapse.agent', Command) and (Pos(Lowercase(Agent), Lowercase(Command)) > 0);
end;

{ Windows does not let anyone write to a program that is running. }
function IsRunning(Path: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := False;
  if FileExists(Path) then
    try
      Stream := TFileStream.Create(Path, ReadAndWrite);
      Stream.Free;
    except
      Result := True;
    end;
end;

{ The background part stops between two files, never in the middle of one. }
function AgentStops: Boolean;
var
  Tries: Integer;
begin
  for Tries := 1 to 50 do
  begin
    if not IsRunning(Agent) then
      Break;
    Sleep(200);
  end;
  Result := not IsRunning(Agent);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Event: Cardinal;
begin
  Result := '';
  if IsRunning(ExpandConstant('{app}\Lapse.exe')) then
  begin
    Result := CloseWindow;
    Exit;
  end;
  if not IsRunning(Agent) then
    Exit;
  StartAgain := IsWatching;
  Event := OpenEvent(CanSignal, 0, 'Local\dev.lapse.agent.stop');
  if Event <> 0 then
  begin
    SetEvent(Event);
    CloseHandle(Event);
  end;
  if not AgentStops then
    Result := AnswerFirst;
end;

{ Also after a cancelled update, so Lapse never stays off by accident. }
procedure DeinitializeSetup;
var
  Code: Integer;
begin
  if StartAgain then
    Exec(Agent, 'run', '', SW_HIDE, ewNoWait, Code);
end;

{ Runs after the person confirms. Only turns off this copy. }
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Code: Integer;
  Problem: String;
begin
  if Step <> usUninstall then
    Exit;
  Problem := '';
  if IsRunning(ExpandConstant('{app}\Lapse.exe')) then
    Problem := CloseWindow
  else if IsWatching then
    if not Exec(Agent, 'uninstall', '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
      Problem := AnswerFirst;
  if (Problem = '') and not AgentStops then
    Problem := AnswerFirst;
  if Problem <> '' then
  begin
    SuppressibleMsgBox(Problem, mbError, MB_OK, IDOK);
    Abort;
  end;
end;
