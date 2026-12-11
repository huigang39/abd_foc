#if Ver < EncodeVer(7, 0, 0)
  #error Inno Setup 7 or newer is required.
#endif
#if !defined(AppVersion) || !defined(PayloadDir) || !defined(DistDir)
  #error Use scripts/packaging/package_windows.ps1 to supply the version and payload.
#endif
#ifndef InstallerAppId
  #define InstallerAppId "{{B26F7DF2-A603-4F7C-AF3D-75163BB547DA}"
#endif
#ifndef NpcapInstallMode
  #define NpcapInstallMode "interactive"
#endif

[Setup]
SetupArchitecture=x64
AppId={#InstallerAppId}
AppName=ABD-FOC
AppVersion={#AppVersion}
AppVerName=ABD-FOC {#AppVersion}
VersionInfoVersion={#AppVersion}
DefaultDirName={autopf}\ABD-FOC
DefaultGroupName=ABD-FOC
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0
UninstallDisplayIcon={app}\abd_foc.exe
OutputDir={#DistDir}
OutputBaseFilename=ABD-FOC-{#AppVersion}-windows-x64-setup
SetupIconFile=..\..\assets\app_icon.ico
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
CloseApplications=no
RestartApplications=no

[Languages]
Name: "zhcn"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[LangOptions]
zhcn.DialogFontName=Microsoft YaHei UI
zhcn.WelcomeFontName=Microsoft YaHei UI

[CustomMessages]
zhcn.WaitForAppFailed=无法等待 ABD-FOC 退出. 请先关闭应用, 再重新运行安装程序
en.WaitForAppFailed=Cannot wait for ABD-FOC to exit. Close it and run Setup again.
zhcn.AppStillRunning=ABD-FOC 尚未退出. 请先关闭应用, 再重新运行安装程序
en.AppStillRunning=ABD-FOC is still running. Close it and run Setup again.
zhcn.DeviceRuntime=正在安装设备通信驱动...
en.DeviceRuntime=Installing device communication drivers...
zhcn.DriverFailed=设备驱动安装失败(%1, 错误码 %2). 请重试安装
en.DriverFailed=Device driver installation failed (%1, exit code %2). Please retry Setup.
zhcn.NpcapFailed=Npcap 未安装完成, EtherCAT 暂不可用. 请完成 Npcap 安装向导后重试
en.NpcapFailed=Npcap installation did not complete. Finish the Npcap setup wizard and retry.
zhcn.NpcapInteractive=此安装包包含 Npcap 安装向导, 不能在未安装 Npcap 的电脑上静默安装
en.NpcapInteractive=This package includes an interactive Npcap setup wizard. Silent installation requires Npcap to be installed already.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#PayloadDir}\runtime\jlink\drivers\*"; DestDir: "{tmp}\abd-device-drivers"; Flags: dontcopy recursesubdirs
Source: "{#PayloadDir}\runtime\npcap\npcap-installer.exe"; DestDir: "{tmp}\abd-device-runtime"; Flags: dontcopy
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#PayloadDir}\projects\*"; DestDir: "{commondocs}\ABD-FOC\Projects"; Flags: onlyifdoesntexist uninsneveruninstall recursesubdirs createallsubdirs

[Dirs]
Name: "{commondocs}\ABD-FOC\Projects"; Permissions: users-modify; Flags: uninsneveruninstall

[Icons]
Name: "{group}\ABD-FOC"; Filename: "{app}\abd_foc.exe"; WorkingDir: "{app}"
Name: "{group}\ABD-FOC Projects"; Filename: "{commondocs}\ABD-FOC\Projects"
Name: "{autodesktop}\ABD-FOC"; Filename: "{app}\abd_foc.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\abd_foc.exe"; Description: "{cm:LaunchProgram,ABD-FOC}"; WorkingDir: "{app}"; Flags: nowait postinstall skipifsilent runasoriginaluser; Check: CanLaunchNewInstall
Filename: "{app}\abd_foc.exe"; WorkingDir: "{app}"; Flags: nowait runasoriginaluser; Check: CanLaunchUpdate


[Code]
var
  DeviceRestartRequired: Boolean;

function OpenProcess(Access: LongWord; Inherit: Boolean; ProcessId: LongWord): THandle;
  external 'OpenProcess@kernel32.dll stdcall';
function WaitForSingleObject(Handle: THandle; Milliseconds: LongWord): LongWord;
  external 'WaitForSingleObject@kernel32.dll stdcall';
function CloseHandle(Handle: THandle): Boolean;
  external 'CloseHandle@kernel32.dll stdcall';

function IsAppUpdate: Boolean;
begin
  Result := ExpandConstant('{param:APPUPDATE|0}') = '1';
end;

function CanLaunchNewInstall: Boolean;
begin
  Result := (not IsAppUpdate) and (not DeviceRestartRequired);
end;

function CanLaunchUpdate: Boolean;
begin
  Result := IsAppUpdate and (not DeviceRestartRequired);
end;

function NpcapInstalled: Boolean;
begin
  Result := FileExists(ExpandConstant('{sys}\Npcap\wpcap.dll')) and
    FileExists(ExpandConstant('{sys}\Npcap\Packet.dll')) and
    RegKeyExists(HKLM, 'SYSTEM\CurrentControlSet\Services\npcap');
end;

function InstallUsbDriver(const Name: String): String;
var
  ExitCode: Integer;
  Parameters: String;
begin
  Result := '';
  Parameters := '/add-driver "' + ExpandConstant('{tmp}\abd-device-drivers\') + Name + '" /install';
  Log('J-Link driver: ' + Parameters);
  if not ExecWithNativeSysDir(ExpandConstant('{sys}\pnputil.exe'), Parameters, '', SW_HIDE, ewWaitUntilTerminated, ExitCode) then begin
    Result := FmtMessage(ExpandConstant('{cm:DriverFailed}'), [Name, IntToStr(ExitCode)]);
    Exit;
  end;
  Log('J-Link driver exit code: ' + IntToStr(ExitCode));
  if ExitCode = 3010 then
    DeviceRestartRequired := True
  else if ExitCode <> 0 then
    Result := FmtMessage(ExpandConstant('{cm:DriverFailed}'), [Name, IntToStr(ExitCode)]);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  ExitCode: Integer;
  Parameters: String;
begin
  Result := '';
#if NpcapInstallMode == "interactive"
  if WizardSilent and (not NpcapInstalled) then begin
    Result := ExpandConstant('{cm:NpcapInteractive}');
    Exit;
  end;
#endif
  WizardForm.StatusLabel.Caption := ExpandConstant('{cm:DeviceRuntime}');
  ExtractTemporaryFiles('{tmp}\abd-device-drivers\*');
  Result := InstallUsbDriver('JLink.inf');
  if Result <> '' then Exit;
  Result := InstallUsbDriver('JLinkWinUSB.inf');
  if Result <> '' then Exit;
  if not NpcapInstalled then begin
    ExtractTemporaryFiles('{tmp}\abd-device-runtime\npcap-installer.exe');
    Parameters := '/winpcap_mode=disabled /dot11_support=disabled /no_kill=yes';
#if NpcapInstallMode == "oem"
    Parameters := '/S /winpcap_mode=no /dot11_support=no /no_kill=yes';
#endif
    if not Exec(ExpandConstant('{tmp}\abd-device-runtime\npcap-installer.exe'), Parameters, '', SW_SHOWNORMAL, ewWaitUntilTerminated, ExitCode) then begin
      Result := FmtMessage(ExpandConstant('{cm:DriverFailed}'), ['Npcap', IntToStr(ExitCode)]);
      Exit;
    end;
    Log('Npcap installer exit code: ' + IntToStr(ExitCode));
    if ExitCode = 350 then begin
      NeedsRestart := True;
      Result := FmtMessage(ExpandConstant('{cm:DriverFailed}'), ['Npcap', IntToStr(ExitCode)]);
      Exit;
    end;
    if ExitCode = 3010 then
      DeviceRestartRequired := True
    else if ((ExitCode <> 0) and (ExitCode <> 2)) then begin
      Result := FmtMessage(ExpandConstant('{cm:DriverFailed}'), ['Npcap', IntToStr(ExitCode)]);
      Exit;
    end;
    if not NpcapInstalled then
      Result := ExpandConstant('{cm:NpcapFailed}');
  end;
end;

function NeedRestart: Boolean;
begin
  Result := DeviceRestartRequired;
end;

function InitializeSetup: Boolean;
var
  Pid: Integer;
  ProcessHandle: THandle;
  WaitResult: LongWord;
begin
  Result := True;
  Pid := StrToIntDef(ExpandConstant('{param:WAITPID|0}'), 0);
  if Pid = 0 then begin
    if IsAppUpdate then Result := False;
    Exit;
  end;
  if Pid < 0 then begin
    Result := False;
    Exit;
  end;
  ProcessHandle := OpenProcess($00100000, False, Pid);
  if ProcessHandle = 0 then begin
    Result := DLLGetLastError = 87;
    if not Result then
      MsgBox(ExpandConstant('{cm:WaitForAppFailed}'), mbError, MB_OK);
    Exit;
  end;
  try
    WaitResult := WaitForSingleObject(ProcessHandle, 60000);
    Result := WaitResult = 0;
    if not Result then
      MsgBox(ExpandConstant('{cm:AppStillRunning}'), mbError, MB_OK);
  finally
    CloseHandle(ProcessHandle);
  end;
end;
