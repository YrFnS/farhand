; The Windows installer. docs/release.md has the command that builds it.
; For one person and without an administrator, into the folder that
; windows.ps1 uses too.
#ifndef Version
  #error Say the version: /DVersion=0.1.0
#endif
#ifndef Files
  #error Say where the finished files are: /DFiles=C:\...\files
#endif

[Setup]
AppId={{7C0B7C5E-6B0D-4B0E-9B53-6A3B7D0F2E41}
AppName=farhand
AppVersion={#Version}
AppPublisher=YrFnS
AppPublisherURL=https://github.com/YrFnS/farhand
DefaultDirName={localappdata}\Programs\farhand
DisableDirPage=yes
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.19044
SetupIconFile=..\crates\desktop\assets\icon.ico
UninstallDisplayIcon={app}\farhand.exe
OutputBaseFilename=farhand-{#Version}-windows-x64-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
; farhand is asked to quit below, which lets go of held keys first.
CloseApplications=no

[InstallDelete]
; Those of an older FFmpeg have other names and would stay.
Type: files; Name: "{app}\avcodec-*.dll"
Type: files; Name: "{app}\avutil-*.dll"
Type: files; Name: "{app}\swresample-*.dll"
Type: files; Name: "{app}\swscale-*.dll"

[Files]
Source: "{#Files}\*"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\farhand"; Filename: "{app}\farhand.exe"; Comment: "Control your own devices from each other"

[Registry]
; farhand's own switch writes this. It goes when farhand does.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "farhand"; Flags: uninsdeletevalue dontcreatekey

[Run]
Filename: "{app}\farhand.exe"; Description: "Start farhand"; Flags: nowait postinstall skipifsilent

[Code]
function IsFree(Path: String): Boolean;
var
  Stream: TFileStream;
begin
  Result := True;
  if not FileExists(Path) then
    Exit;
  try
    Stream := TFileStream.Create(Path, fmOpenReadWrite);
    Stream.Free;
  except
    Result := False;
  end;
end;

{ Ends farhand as its own button does. Whether its file can be replaced. }
function StopFarhand: Boolean;
var
  Path: String;
  Code, Tries: Integer;
begin
  Path := ExpandConstant('{app}\farhand.exe');
  Result := IsFree(Path);
  if Result then
    Exit;
  Exec(Path, 'quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for Tries := 1 to 50 do
  begin
    Result := IsFree(Path);
    if Result then
      Exit;
    Sleep(200);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  if not StopFarhand then
    Result := 'farhand is still running. Quit it with its icon next to the clock, then try again.';
end;

function InitializeUninstall: Boolean;
begin
  Result := StopFarhand;
  if not Result then
    SuppressibleMsgBox('farhand is still running. Quit it with its icon next to the clock, then try again.', mbError, MB_OK, IDOK);
end;
