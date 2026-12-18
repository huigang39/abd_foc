#if !defined(AppVersion) || !defined(PayloadDir) || !defined(DistDir)
  #error Use package_public.ps1
#endif

[Setup]
#if Ver >= EncodeVer(7, 0, 0)
SetupArchitecture=x64
#endif
AppId={{A9046E3A-9992-48CD-A65B-3AB2C6C23B93}
AppName=ABD-FOC
AppVersion={#AppVersion}
AppVerName=ABD-FOC {#AppVersion}
VersionInfoVersion={#NumericVersion}
VersionInfoProductName=ABD-FOC
VersionInfoDescription=ABD-FOC
DefaultDirName={localappdata}\Programs\ABD-FOC
DefaultGroupName=ABD-FOC
UsePreviousGroup=no
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64os
ArchitecturesInstallIn64BitMode=x64os
MinVersion=10.0
UninstallDisplayIcon={app}\rtstudio.exe
OutputDir={#DistDir}
OutputBaseFilename=ABD-FOC-{#AppVersion}-windows-x64-setup
SetupIconFile=..\..\assets\app_icon.ico
WizardStyle=modern
Compression=lzma2/fast
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
UsePreviousAppDir=yes
Uninstallable=not IsTestInstall
CreateUninstallRegKey=not IsTestInstall

[Languages]
Name: "zhcn"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"

[LangOptions]
zhcn.DialogFontName=Microsoft YaHei UI
zhcn.WelcomeFontName=Microsoft YaHei UI

[Files]
Source: "{#PayloadDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\ABD-FOC"; Filename: "{app}\rtstudio.exe"; WorkingDir: "{app}"; Check: not IsTestInstall

[Code]
function IsTestInstall: Boolean;
begin
  Result := WizardSilent and (ExpandConstant('{param:Portable|0}') = '1');
end;

procedure RetireLegacyLink(OldLink, NewLink, Target: String);
var
  Shell, Link: Variant;
begin
  if not FileExists(OldLink) or not FileExists(NewLink) then Exit;
  try
    Shell := CreateOleObject('WScript.Shell');
    Link := Shell.CreateShortcut(OldLink);
    if (CompareText(Link.TargetPath, Target) <> 0) or (Link.Arguments <> '') then Exit;
    Link := Shell.CreateShortcut(NewLink);
    if CompareText(Link.TargetPath, Target) <> 0 then Exit;
    if DeleteFile(OldLink) then RemoveDir(ExtractFileDir(OldLink));
  except
    Log('Kept previous shortcut: ' + GetExceptionMessage);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) and not IsTestInstall then
    RetireLegacyLink(ExpandConstant('{userprograms}\RTStudio\RTStudio.lnk'),
                     ExpandConstant('{group}\ABD-FOC.lnk'),
                     ExpandConstant('{app}\rtstudio.exe'));
end;
