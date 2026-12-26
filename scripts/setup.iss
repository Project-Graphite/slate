#ifndef Variant
  #define Variant ""
#endif

[Setup]
AppId={{5E0A4C6D-8F21-4B7E-A3C9-6D1F2E9B7A54}{#Variant}
AppName=Slate{#Variant}
AppVersion={#Version}
AppVerName=Slate{#Variant} {#Version}
AppPublisher=Project Graphite
AppPublisherURL=https://github.com/Project-Graphite/slate
AppSupportURL=https://github.com/Project-Graphite/slate/issues
AppUpdatesURL=https://github.com/Project-Graphite/slate/releases
AppCopyright=Copyright (c) 2026 Project Graphite contributors
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Slate{#Variant}
UsePreviousAppDir=no
DisableDirPage=yes
DisableProgramGroupPage=yes
LicenseFile=..\LICENSE
PrivilegesRequired=lowest
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputBaseFilename=Slate-Setup-{#Version}
SetupIconFile=..\agent\assets\slate.ico
UninstallDisplayIcon={app}\Slate.exe
UninstallDisplayName=Slate{#Variant}
WizardStyle=modern dynamic
Compression=lzma2
SolidCompression=yes
CloseApplications=no

[Files]
Source: "{#Program}"; DestDir: "{app}"; DestName: "Slate.exe"; Flags: ignoreversion
Source: "{#Package}"; DestDir: "{app}"; DestName: "Slate.apk"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\NOTICE.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\agent\target\LICENCES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Tasks]
Name: "startup"; Description: "Start Slate with Windows"; Check: FirstTime

[Icons]
Name: "{autoprograms}\Slate{#Variant}"; Filename: "{app}\Slate.exe"; WorkingDir: "{app}"; Comment: "Your PC on a phone or tablet"

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Slate{#Variant}"; ValueData: """{app}\Slate.exe"""; Tasks: startup
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "Slate{#Variant}"; Flags: dontcreatekey uninsdeletevalue
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"; ValueType: none; ValueName: "Slate{#Variant}"; Flags: dontcreatekey uninsdeletevalue

[Run]
Filename: "{app}\Slate.exe"; WorkingDir: "{app}"; Description: "Open Slate"; Flags: nowait postinstall skipifsilent
Filename: "{app}\Slate.exe"; WorkingDir: "{app}"; Flags: nowait; Check: RestartSilently

[UninstallDelete]
Type: files; Name: "{app}\Slate.exe.*"
Type: files; Name: "{app}\Slate.apk.*"
Type: files; Name: "{app}\Slate.previous-*"
Type: dirifempty; Name: "{app}"

[Code]
var
  WasRunning: Boolean;
  Previous: String;

function Running(): Boolean;
begin
  Result := CheckForMutexes('Local\ProjectGraphite.Slate{#Variant}');
end;

function FirstTime(): Boolean;
begin
  Result := not DirExists(ExpandConstant('{localappdata}\Slate{#Variant}'));
end;

function Stopped(): Boolean;
var
  Window: HWND;
  Attempt: Integer;
begin
  Window := FindWindowByClassName('SlateAgent{#Variant}');
  if Window <> 0 then
    PostMessage(Window, 16, 0, 0);
  for Attempt := 1 to 50 do
    if Running() then
      Sleep(200);
  Result := not Running();
end;

function RestartSilently(): Boolean;
begin
  Result := WasRunning and WizardSilent();
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Target: String;
begin
  Result := '';
  WasRunning := Running();
  if not Stopped() then
  begin
    Result := 'Slate is still running. Choose Quit from its tray icon, then try again.';
    Exit;
  end;
  Target := ExpandConstant('{app}\Slate.exe');
  DelTree(ExpandConstant('{app}\Slate.previous-*'), False, True, False);
  if FileExists(Target) then
  begin
    Previous := ExpandConstant('{app}\Slate.previous-') + GetDateTimeString('yyyymmddhhnnss', #0, #0) + '.exe';
    if not RenameFile(Target, Previous) then
    begin
      Previous := '';
      Result := 'Slate.exe could not be replaced. Close it, then try again.';
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and (Previous <> '') then
  begin
    DeleteFile(Previous);
    Previous := '';
  end;
end;

procedure DeinitializeSetup();
begin
  if Previous <> '' then
  begin
    DeleteFile(ExpandConstant('{app}\Slate.exe'));
    RenameFile(Previous, ExpandConstant('{app}\Slate.exe'));
  end;
end;

function InitializeUninstall(): Boolean;
begin
  Result := Stopped();
  while not Result and (SuppressibleMsgBox('Choose Quit from Slate''s tray icon, then try again.', mbError, MB_RETRYCANCEL, IDCANCEL) = IDRETRY) do
    Result := Stopped();
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Data, Report, Options: String;
  Left: TArrayOfString;
  Said: String;
  Code, Line: Integer;
  Forget: Boolean;
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  Data := ExpandConstant('{localappdata}\Slate{#Variant}');
  Forget := False;
  if not UninstallSilent() and DirExists(Data) then
    Forget := MsgBox('Also delete your Slate settings, paired devices and saved sign-ins?' + #13#10#13#10 + 'Choose No to keep them for a later install.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES;
  Report := ExpandConstant('{tmp}\left.txt');
  Options := '--uninstall "' + Report + '"';
  if Forget then
    Options := Options + ' --forget';
  if not Exec(ExpandConstant('{app}\Slate.exe'), Options, '', SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    SuppressibleMsgBox('Slate could not clean up after itself. Its temperature helper, firewall rules and mods may still be there.', mbError, MB_OK, IDOK)
  else if LoadStringsFromFile(Report, Left) then
  begin
    Said := '';
    for Line := 0 to GetArrayLength(Left) - 1 do
      Said := Said + Left[Line] + #13#10;
    if Said <> '' then
    begin
      Log(Said);
      SuppressibleMsgBox(Said, mbInformation, MB_OK, IDOK);
    end;
  end;
  if Forget and DirExists(Data + '\mods') then
    SuppressibleMsgBox('Your settings stay in ' + Data + ', because some mods are still there. Delete that folder yourself when you no longer need it.', mbInformation, MB_OK, IDOK)
  else if Forget and not DelTree(Data, True, True, True) then
    SuppressibleMsgBox('Some files stay in ' + Data + '.', mbInformation, MB_OK, IDOK);
end;
