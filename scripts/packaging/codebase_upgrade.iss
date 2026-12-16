// Included only by the full installer. Keep the old tree intact, outside the
// recursive source inventory. The App's component overrides live elsewhere.
var
  PreviousLibrary: String;

procedure CurStepChanged(CurStep: TSetupStep);
var
  LibraryDir, BackupDir, ErrorText: String;
begin
  if CurStep = ssInstall then begin
    LibraryDir := ExpandConstant('{app}\codebase');
    if not DirExists(LibraryDir) then Exit;
    if not FileExists(ExpandConstant('{app}\rtcode.exe')) and
       not FileExists(LibraryDir + '\library.json') then Exit;
    BackupDir := ExpandConstant('{app}\codebase-backup-') +
                 GetDateTimeString('yyyymmdd-hhnnss', '-', ':');
    if not RenameFile(LibraryDir, BackupDir) then begin
      ErrorText := FmtMessage(CustomMessage('LibraryBackupFailed'), [LibraryDir]);
      Log(ErrorText);
      SuppressibleMsgBox(ErrorText, mbError, MB_OK, IDOK);
      Abort;
    end;
    PreviousLibrary := BackupDir;
    Log('Previous firmware library saved in ' + BackupDir);
  end else if CurStep = ssPostInstall then
    PreviousLibrary := '';
end;

procedure DeinitializeSetup;
var
  LibraryDir, ErrorText: String;
begin
  if PreviousLibrary = '' then Exit;
  LibraryDir := ExpandConstant('{app}\codebase');
  if DirExists(LibraryDir) then
    RenameFile(LibraryDir, PreviousLibrary + '-partial');
  if not RenameFile(PreviousLibrary, LibraryDir) then begin
    ErrorText := FmtMessage(CustomMessage('LibraryRestoreFailed'), [PreviousLibrary]);
    Log(ErrorText);
    SuppressibleMsgBox(ErrorText, mbError, MB_OK, IDOK);
  end;
end;
