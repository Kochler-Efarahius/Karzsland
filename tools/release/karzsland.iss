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

; 覆盖升级前先清空程序自带资源目录（data/ 与 assets/），防止旧版本残留文件堆积。
; 用户数据不在 {app}：便携版 = exe 旁 userdata/（旧名 用户数据_user 沿用）、
; 安装版 = %LOCALAPPDATA%\Karzsland\userdata/，均不受影响。
[InstallDelete]
Type: filesandordirs; Name: "{app}\data"
Type: filesandordirs; Name: "{app}\assets"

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
var
  C: Integer; Root: String;
begin
  { 默认目录不硬编码盘符：跳过系统盘，取第一个「固定磁盘且目标目录可用」的盘根 }
  Result := ExpandConstant('{localappdata}\Programs\Karzsland');
  { PascalScript 的 for 只支持整数循环变量（Char 直接 for 会 Type mismatch），用 Ord/Chr }
  for C := Ord('C') to Ord('Z') do
  begin
    Root := Format('%s', [Chr(C)]) + ':\';
    // {sd} 展开后是不带反斜杠的盘符（如 C:），所以比较时不给本侧补反斜杠，否则系统盘永远比不相等、不会被跳过
    if (CompareText(Format('%s', [Chr(C)]) + ':', ExpandConstant('{sd}')) <> 0) and (GetDriveTypeW(Root) = 3)
       and CanUse(Format('%s', [Chr(C)]) + ':\Karzsland') then
    begin
      Result := Format('%s', [Chr(C)]) + ':\Karzsland';
      Break;
    end;
  end;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
begin
  Result := True;
  if CurPageID = wpSelectDir then begin
    Result := CanUse(WizardDirValue);
    if not Result then SuppressibleMsgBox('目录不可写、空间不足或已有其他文件，请选择空的子目录。', mbError, MB_OK, IDOK);
  end;
end;

// 不删除、不改名。以写入及删除权限试开现有 EXE，确保可替换后才开始复制。
function OpenExisting(Name: String; Access, Share, Security, Creation, Flags, Template: LongWord): Integer;
  external 'CreateFileW@kernel32.dll stdcall';
function ReleaseFile(Handle: Integer): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

function Replaceable(Name: String): Boolean;
var Handle: Integer;
begin
  Result := True;
  if not FileExists(Name) then Exit;
  // GENERIC_WRITE | DELETE, OPEN_EXISTING，不请求 DELETE_ON_CLOSE。
  Handle := OpenExisting(Name, $40010000, 0, 0, 3, 0, 0);
  Result := Handle <> -1;
  if Result then ReleaseFile(Handle);
end;

function BusyFile(Dir: String): String;
var R: TFindRec;
begin
  Result := Dir + 'Karzsland.exe';
  if not Replaceable(Result) then Exit;
  Result := '';
  if FindFirst(Dir + 'unins???.exe', R) then begin
    try
      repeat
        if not Replaceable(Dir + R.Name) then begin
          Result := Dir + R.Name;
          Break;
        end;
      until not FindNext(R);
    finally
      FindClose(R);
    end;
  end;
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var Dir, Busy: String; Attempt: Integer;
begin
  Result := '';
  if not CanUse(WizardDirValue) then begin
    Result := '无法使用该目录，请返回选择其他目录。';
    Exit;
  end;
  Dir := AddBackslash(WizardDirValue);
  for Attempt := 0 to 60 do begin
    Busy := BusyFile(Dir);
    if Busy = '' then Exit;
    if Attempt = 0 then Log('Waiting for replace access: ' + Busy);
    if Attempt < 60 then Sleep(250);
  end;
  Result := '暂时无法替换 ' + ExtractFileName(Busy) +
    '。请正常退出 Karzsland，确认目录可写后稍等片刻再重试。';
end;
