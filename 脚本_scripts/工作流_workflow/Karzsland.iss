[Setup]
AppId=Karzsland.55e7b0ba-b87c-4e98-8408-09a3828917c2
AppName=Karzsland
AppVersion={#Version}
VersionInfoVersion={#Version}.0
VersionInfoProductVersion={#Version}.0
VersionInfoProductName=Karzsland
SetupIconFile={#SourceRoot}\crates\kz-app\assets\Karzsland.ico
UninstallDisplayIcon={app}\Karzsland.exe
DefaultDirName={code:DefaultPath}
UsePreviousAppDir=yes
DisableDirPage=no
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
OutputDir={#Dest}
OutputBaseFilename=Karzsland-v{#Version}-Setup
Compression=lzma2/fast
SolidCompression=yes
CloseApplications=no
RestartApplications=no
AllowRootDirectory=no
WizardStyle=modern
ChangesEnvironment=no

[Languages]
Name: "zhCN"; MessagesFile: "{#Chinese}"

[Messages]
ButtonInstall=立即安装(&I)

[Tasks]
Name: desktopicon; Description: "创建桌面快捷方式"
Name: startmenu; Description: "添加到开始菜单"

[Files]
Source: "{#Stage}\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{userdesktop}\Karzsland"; Filename: "{app}\Karzsland.exe"; Tasks: desktopicon
Name: "{userprograms}\Karzsland"; Filename: "{app}\Karzsland.exe"; Tasks: startmenu

[Run]
Filename: "{app}\Karzsland.exe"; Description: "启动 Karzsland"; Flags: postinstall nowait skipifsilent

[Code]
function GetDriveTypeW(Root: String): Integer;
  external 'GetDriveTypeW@kernel32.dll stdcall';

function EmptyFolder(Dir: String): Boolean;
var R: TFindRec;
begin
  Result := True;
  if FindFirst(AddBackslash(Dir) + '*', R) then begin
    try
      repeat
        if (R.Name <> '.') and (R.Name <> '..') then begin
          Result := False;
          Break;
        end;
      until not FindNext(R);
    finally
      FindClose(R);
    end;
  end;
end;

function Upgrade(Dir: String): Boolean;
var Previous: String;
begin
  Result := RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Uninstall\Karzsland.55e7b0ba-b87c-4e98-8408-09a3828917c2_is1', 'InstallLocation', Previous)
    and (CompareText(RemoveBackslashUnlessRoot(Previous), Dir) = 0);
end;

function CanUse(Dir: String): Boolean;
var Parent, Probe: String; Free, Total: Int64;
begin
  Result := False;
  Dir := RemoveBackslashUnlessRoot(ExpandFileName(Dir));
  if (Length(Dir) <= 3) or FileExists(Dir) or FileExists(AddBackslash(Dir) + 'portable.flag') then Exit;
  if DirExists(Dir) and not Upgrade(Dir) and not EmptyFolder(Dir) then Exit;
  Parent := Dir;
  while not DirExists(Parent) do begin
    if ExtractFileDir(Parent) = Parent then Exit;
    Parent := ExtractFileDir(Parent);
  end;
  if not GetSpaceOnDisk64(Parent, Free, Total) or (Free < {#RequiredBytes}) then Exit;
  Probe := AddBackslash(Parent) + 'Karzsland-write-' + IntToStr(Random(100000000));
  if CreateDir(Probe) then Result := RemoveDir(Probe);
end;

function DefaultPath(Param: String): String;
begin
  Result := 'D:\Karzsland';
  if (GetDriveTypeW('D:\') <> 3) or not CanUse(Result) then
    Result := ExpandConstant('{localappdata}\Programs\Karzsland');
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = wpSelectDir then begin
    Result := CanUse(WizardDirValue);
    if not Result then SuppressibleMsgBox('目录不可写、空间不足或已有其他文件，请选择空的子目录。', mbError, MB_OK, IDOK);
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var Exe: String; Stream: TFileStream;
begin
  Result := '';
  if not CanUse(WizardDirValue) then begin
    Result := '无法使用该目录，请返回选择其他目录。';
    Exit;
  end;
  Exe := AddBackslash(WizardDirValue) + 'Karzsland.exe';
  if FileExists(Exe) then begin
    try
      Stream := TFileStream.Create(Exe, fmOpenReadWrite or fmShareExclusive);
      Stream.Free;
    except
      Result := '请正常退出 Karzsland 后重试。';
    end;
  end;
end;
