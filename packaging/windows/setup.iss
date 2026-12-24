; letterpin-setup.exe: puts Letterpin into place for the person who runs it. No administrator is needed, and nothing outside
; of HKEY_CURRENT_USER is changed. Made by packaging\windows\build.ps1:
;
;   ISCC /DVersion=0.4.0 /DExe=<letterpin.exe> /DIcon=<letterpin.ico> /DNotices=<THIRD-PARTY-NOTICES.md> /O<folder> setup.iss
;
; Besides the switches of Inno Setup (/VERYSILENT, /DIR=, /TASKS=) it knows two for a rehearsal, which touches nothing that is
; in use; the uninstaller wants the same two:
;
;   /REGISTRY=Software\Rehearsal   everything is written there instead of HKEY_CURRENT_USER\Software
;   /PROGRAMS=<folder>             the shortcut goes there instead of into the Start menu

#if !defined(Version) || !defined(Exe) || !defined(Icon) || !defined(Notices)
  #error It is started by packaging\windows\build.ps1
#endif
#ifndef Arch
  #define Arch "x64compatible"
#endif
#ifndef Name
  #define Name "letterpin-setup"
#endif

[Setup]
AppId={{7C0B7E55-3C0E-4C0B-9A5F-6A1F2B7D4E91}
AppName=Letterpin
AppVersion={#Version}
AppVerName=Letterpin {#Version}
AppPublisher=Letterpin
AppPublisherURL=https://github.com/Piwqust/Letterpin
AppSupportURL=https://github.com/Piwqust/Letterpin/issues
AppUpdatesURL=https://github.com/Piwqust/Letterpin/releases
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\Letterpin
; Letterpin always lies in one place: the way back from an older one is looked for there.
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed={#Arch}
ArchitecturesInstallIn64BitMode={#Arch}
; Windows 10, 1809
MinVersion=10.0.17763
OutputBaseFilename={#Name}
SetupIconFile={#Icon}
UninstallDisplayIcon={app}\Letterpin.exe
UninstallDisplayName=Letterpin
CreateUninstallRegKey=not IsRehearsal
WizardStyle=modern dynamic
Compression=lzma2/ultra64
SolidCompression=yes
; Letterpin is asked to end by itself, which saves what is open in it.
CloseApplications=no
ChangesAssociations=yes
ChangesEnvironment=yes
ShowLanguageDialog=no
LanguageDetectionMethod=uilanguage
#ifdef Sign
SignTool=sign
SignedUninstaller=yes
#endif

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[CustomMessages]
en.OpenWith=Open in Letterpin:
ru.OpenWith=Открывать в Letterpin:
en.Texts=Markdown, notes, logs and other texts
ru.Texts=Markdown, заметки, логи и другие тексты
en.Code=Settings, data and source code
ru.Code=Настройки, данные и исходный код
en.Path=The command "letterpin" in a terminal
ru.Path=Команда «letterpin» в терминале
en.More=Also:
ru.More=Ещё:
en.Desktop=A shortcut on the desktop
ru.Desktop=Ярлык на рабочем столе
en.OldStays=The older installation in %1 could not be removed. Letterpin was not installed.
ru.OldStays=Не удалось убрать прежнюю установку в %1. Letterpin не установлен.
en.StillRuns=Letterpin is still running and could not be ended. Close it and try again.
ru.StillRuns=Letterpin ещё работает, и завершить его не удалось. Закройте его и попробуйте снова.
en.Comment=Opens any text file
ru.Comment=Открывает любой текстовый файл

[Tasks]
Name: "texts"; Description: "{cm:Texts}"; GroupDescription: "{cm:OpenWith}"
Name: "code"; Description: "{cm:Code}"; GroupDescription: "{cm:OpenWith}"; Flags: unchecked
Name: "path"; Description: "{cm:Path}"; GroupDescription: "{cm:More}"
Name: "desktop"; Description: "{cm:Desktop}"; GroupDescription: "{cm:More}"; Flags: unchecked

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "Letterpin.exe"; Flags: ignoreversion
Source: "types.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#Notices}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{code:Programs}\Letterpin"; Filename: "{app}\Letterpin.exe"; Comment: "{cm:Comment}"
Name: "{userdesktop}\Letterpin"; Filename: "{app}\Letterpin.exe"; Comment: "{cm:Comment}"; Tasks: desktop; Check: not IsRehearsal

[Run]
Filename: "{app}\Letterpin.exe"; Description: "{cm:LaunchProgram,Letterpin}"; Flags: nowait postinstall skipifsilent

[Code]
function Root: String;
begin
  Result := ExpandConstant('{param:REGISTRY|Software}');
end;

function IsRehearsal: Boolean;
begin
  Result := Root <> 'Software';
end;

function Programs(Param: String): String;
begin
  Result := ExpandConstant('{param:PROGRAMS|}');
  if Result = '' then
    Result := ExpandConstant('{userprograms}');
end;

function Classes: String;
begin
  Result := Root + '\Classes';
end;

{ Where what opened a kind of file before Letterpin is written down. }
function Before: String;
begin
  Result := Root + '\Letterpin\Before';
end;

procedure Put(Key, Name, Value: String);
begin
  if not RegWriteStringValue(HKCU, Key, Name, Value) then
    RaiseException('HKCU\' + Key + ' could not be written');
end;

{ Cuts the first part off, up to the sign. }
function Take(var Text: String; Sign: String): String;
var
  At: Integer;
begin
  At := Pos(Sign, Text);
  if At = 0 then
    At := Length(Text) + 1;
  Result := Copy(Text, 1, At - 1);
  Delete(Text, 1, At);
end;

{ ---- the kinds of files ------------------------------------------------------------------------------------ }

{ One ending with its kind: known to Letterpin, and, if it is wanted, opened by it. }
procedure PutType(Kind, Ending: String; Wanted: Boolean);
var
  Now: String;
begin
  Put(Classes + '\Applications\Letterpin.exe\SupportedTypes', Ending, '');
  Put(Root + '\Letterpin\Capabilities\FileAssociations', Ending, Kind);
  Put(Classes + '\' + Ending + '\OpenWithProgids', Kind, '');
  if not Wanted then
    Exit;
  if not RegQueryStringValue(HKCU, Classes + '\' + Ending, '', Now) then
    Now := '';
  Put(Before, Ending, Now);
  Put(Classes + '\' + Ending, '', Kind);
end;

procedure PutKind(Line, Program_: String; Texts, Code: Boolean);
var
  Name, Title, Kind: String;
  Wanted: Boolean;
begin
  Name := Take(Line, '|');
  Title := Take(Line, '|');
  Kind := 'Letterpin.' + Name;
  Put(Classes + '\' + Kind, '', Title);
  Put(Classes + '\' + Kind + '\DefaultIcon', '', Program_ + ',0');
  Put(Classes + '\' + Kind + '\shell\open\command', '', '"' + Program_ + '" "%1"');
  if (Name = 'Markdown') or (Name = 'Text') then
    Wanted := Texts
  else
    Wanted := Code;
  while Line <> '' do
    PutType(Kind, Take(Line, ' '), Wanted);
end;

{ Every kind of file goes back to what opened it before, unless the person has chosen something else since. }
procedure GiveBack;
var
  Endings: TArrayOfString;
  I: Integer;
  Was, Now: String;
begin
  if not RegGetValueNames(HKCU, Before, Endings) then
    Exit;
  for I := 0 to GetArrayLength(Endings) - 1 do
  begin
    if RegQueryStringValue(HKCU, Classes + '\' + Endings[I], '', Now) and (Pos('Letterpin.', Now) = 1) then
    begin
      RegQueryStringValue(HKCU, Before, Endings[I], Was);
      { Empty is not the same as none: none lets the program of the whole computer through. }
      if Was = '' then
        RegDeleteValue(HKCU, Classes + '\' + Endings[I], '')
      else
        Put(Classes + '\' + Endings[I], '', Was);
    end;
  end;
  RegDeleteKeyIncludingSubkeys(HKCU, Before);
end;

procedure ForgetTypes(Lines: TArrayOfString);
var
  I: Integer;
  Line, Kind, Ending: String;
begin
  for I := 0 to GetArrayLength(Lines) - 1 do
  begin
    Line := Lines[I];
    if (Line = '') or (Line[1] = '#') then
      Continue;
    Kind := 'Letterpin.' + Take(Line, '|');
    Take(Line, '|');
    while Line <> '' do
    begin
      Ending := Classes + '\' + Take(Line, ' ');
      RegDeleteValue(HKCU, Ending + '\OpenWithProgids', Kind);
      { What was made for Letterpin goes, unless somebody else has written into it since. }
      RegDeleteKeyIfEmpty(HKCU, Ending + '\OpenWithProgids');
      RegDeleteKeyIfEmpty(HKCU, Ending);
    end;
    RegDeleteKeyIncludingSubkeys(HKCU, Classes + '\' + Kind);
  end;
end;

{ ---- the command in a terminal ------------------------------------------------------------------------------ }

function Environment: String;
begin
  if IsRehearsal then
    Result := Root + '\Environment'
  else
    Result := 'Environment';
end;

{ The path of the person without our folder. False: it is not in there. }
function PathWithout(Folder: String; var Path: String): Boolean;
var
  Rest, Part: String;
  First: Boolean;
begin
  Result := False;
  First := True;
  if not RegQueryStringValue(HKCU, Environment, 'Path', Rest) then
    Rest := '';
  Path := '';
  while Rest <> '' do
  begin
    Part := Take(Rest, ';');
    if CompareText(RemoveBackslashUnlessRoot(Part), Folder) = 0 then
      Result := True
    else begin
      if not First then
        Path := Path + ';';
      Path := Path + Part;
      First := False;
    end;
  end;
end;

procedure PutPath(Folder: String; Wanted: Boolean);
var
  Path: String;
  There: Boolean;
begin
  There := PathWithout(Folder, Path);
  if There = Wanted then
    Exit;
  if Wanted then
  begin
    if (Path <> '') and (Path[Length(Path)] <> ';') then
      Path := Path + ';';
    Path := Path + Folder;
  end;
  if Path = '' then
    RegDeleteValue(HKCU, Environment, 'Path')
  else if not RegWriteExpandStringValue(HKCU, Environment, 'Path', Path) then
    Log('The path could not be written');
end;

{ ---- a Letterpin that runs, and older installations ---------------------------------------------------------- }

{ Windows lets nobody write into a program that runs. }
function IsFree(Program_: String): Boolean;
var
  Stream: TFileStream;
begin
  try
    Stream := TFileStream.Create(Program_, 2 { to read and to write });
    Stream.Free;
    Result := True;
  except
    Result := False;
  end;
end;

{ Asks it to end. What is open is saved by it. False: its file is still in use. }
function EndLetterpin(Program_: String): Boolean;
var
  Code, I: Integer;
begin
  Result := True;
  { In a rehearsal another Letterpin may be at work, and it would hear this too. }
  if IsRehearsal or not FileExists(Program_) then
    Exit;
  Exec(Program_, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code);
  for I := 1 to 50 do
  begin
    if IsFree(Program_) then
      Exit;
    Sleep(100);
  end;
  Result := False;
end;

{ tools\install.ps1 has written down what it changed, and restore.ps1 beside the program puts that back. False: it could not. }
function RemoveScripted(Folder, Name: String): Boolean;
var
  Code: Integer;
  Words: String;
begin
  Result := True;
  if not FileExists(Folder + '\' + Name + '.exe') or not FileExists(Folder + '\restore.ps1')
    or not FileExists(Folder + '\backup\associations.json') then
    Exit;
  Words := '-NoProfile -ExecutionPolicy Bypass -File "' + Folder + '\restore.ps1" -Remove -Registry "HKCU:\' + Root
    + '" -Programs "' + Programs('') + '"';
  Result := Exec(ExpandConstant('{sys}\WindowsPowerShell\v1.0\powershell.exe'), Words, '', SW_HIDE, ewWaitUntilTerminated, Code)
    and (Code = 0);
  { Its word is not needed twice: the next version would put back what this one has changed. The backup stays. }
  if Result then
    DeleteFile(Folder + '\restore.ps1');
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Folder, Old: String;
begin
  Result := '';
  Folder := ExpandConstant('{app}');
  if not EndLetterpin(Folder + '\Letterpin.exe') then
  begin
    Result := CustomMessage('StillRuns');
    Exit;
  end;
  { Letterpin first: what it found may have been written by Folio, the name it had before. }
  if not RemoveScripted(Folder, 'Letterpin') then
    Result := FmtMessage(CustomMessage('OldStays'), [Folder])
  else begin
    Old := ExtractFileDir(Folder) + '\Folio';
    if not RemoveScripted(Old, 'Folio') then
      Result := FmtMessage(CustomMessage('OldStays'), [Old]);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  Lines: TArrayOfString;
  Program_: String;
  I: Integer;
begin
  if CurStep <> ssPostInstall then
    Exit;
  Program_ := ExpandConstant('{app}\Letterpin.exe');
  if not LoadStringsFromFile(ExpandConstant('{app}\types.txt'), Lines) then
    RaiseException('types.txt could not be read');
  { An older version may have taken more than is wanted now. }
  GiveBack;
  for I := 0 to GetArrayLength(Lines) - 1 do
    if (Lines[I] <> '') and (Lines[I][1] <> '#') then
      PutKind(Lines[I], Program_, WizardIsTaskSelected('texts'), WizardIsTaskSelected('code'));

  Put(Classes + '\Applications\Letterpin.exe', 'FriendlyAppName', 'Letterpin');
  Put(Classes + '\Applications\Letterpin.exe\shell\open\command', '', '"' + Program_ + '" "%1"');
  Put(Root + '\Letterpin\Capabilities', 'ApplicationName', 'Letterpin');
  Put(Root + '\Letterpin\Capabilities', 'ApplicationDescription', 'An editor for Markdown and any other text');
  Put(Root + '\Letterpin\Capabilities', 'ApplicationIcon', Program_ + ',0');
  Put(Root + '\RegisteredApplications', 'Letterpin', Root + '\Letterpin\Capabilities');
  Put(Root + '\Microsoft\Windows\CurrentVersion\App Paths\Letterpin.exe', '', Program_);
  PutPath(ExpandConstant('{app}'), WizardIsTaskSelected('path'));
end;

{ ---- the way back -------------------------------------------------------------------------------------------- }

function InitializeUninstall: Boolean;
begin
  Result := EndLetterpin(ExpandConstant('{app}\Letterpin.exe'));
  if not Result then
    SuppressibleMsgBox(CustomMessage('StillRuns'), mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  Lines: TArrayOfString;
begin
  if CurUninstallStep <> usUninstall then
    Exit;
  { The settings and drafts stay: there may be unsaved texts among them. }
  GiveBack;
  if LoadStringsFromFile(ExpandConstant('{app}\types.txt'), Lines) then
    ForgetTypes(Lines);
  RegDeleteKeyIncludingSubkeys(HKCU, Classes + '\Applications\Letterpin.exe');
  RegDeleteKeyIncludingSubkeys(HKCU, Root + '\Letterpin');
  RegDeleteValue(HKCU, Root + '\RegisteredApplications', 'Letterpin');
  RegDeleteKeyIncludingSubkeys(HKCU, Root + '\Microsoft\Windows\CurrentVersion\App Paths\Letterpin.exe');
  RegDeleteValue(HKCU, Root + '\Microsoft\Windows\CurrentVersion\Run', 'Letterpin');
  PutPath(ExpandConstant('{app}'), False);
end;
