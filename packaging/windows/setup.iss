; bolttext-setup.exe: puts BoltText into place for the person who runs it. No administrator is needed, and nothing outside
; of HKEY_CURRENT_USER is changed. Made by packaging\windows\build.ps1:
;
;   ISCC /DVersion=0.4.0 /DExe=<bolttext.exe> /DIcon=<bolttext.ico> /DNotices=<THIRD-PARTY-NOTICES.md> /O<folder> setup.iss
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
  #define Name "bolttext-setup"
#endif

[Setup]
AppId={{7C0B7E55-3C0E-4C0B-9A5F-6A1F2B7D4E91}
AppName=BoltText
AppVersion={#Version}
AppVerName=BoltText {#Version}
AppPublisher=BoltText
AppPublisherURL=https://github.com/Piwqust/BoltText
AppSupportURL=https://github.com/Piwqust/BoltText/issues
AppUpdatesURL=https://github.com/Piwqust/BoltText/releases
VersionInfoVersion={#Version}
DefaultDirName={localappdata}\Programs\BoltText
; BoltText always lies in one place: the way back from an older one is looked for there.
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
UninstallDisplayIcon={app}\BoltText.exe
UninstallDisplayName=BoltText
CreateUninstallRegKey=not IsRehearsal
WizardStyle=modern dynamic
Compression=lzma2/ultra64
SolidCompression=yes
; BoltText is asked to end by itself, which saves what is open in it.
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
en.OpenWith=Open in BoltText:
ru.OpenWith=Открывать в BoltText:
en.Texts=Markdown, notes, logs and other texts
ru.Texts=Markdown, заметки, логи и другие тексты
en.Code=Settings, data and source code
ru.Code=Настройки, данные и исходный код
en.Path=The command "bolttext" in a terminal
ru.Path=Команда «bolttext» в терминале
en.More=Also:
ru.More=Ещё:
en.Desktop=A shortcut on the desktop
ru.Desktop=Ярлык на рабочем столе
en.OldStays=The older installation in %1 could not be removed. BoltText was not installed.
ru.OldStays=Не удалось убрать прежнюю установку в %1. BoltText не установлен.
en.StillRuns=BoltText is still running and could not be ended. Close it and try again.
ru.StillRuns=BoltText ещё работает, и завершить его не удалось. Закройте его и попробуйте снова.
en.Comment=Opens any text file
ru.Comment=Открывает любой текстовый файл

[Tasks]
Name: "texts"; Description: "{cm:Texts}"; GroupDescription: "{cm:OpenWith}"
Name: "code"; Description: "{cm:Code}"; GroupDescription: "{cm:OpenWith}"; Flags: unchecked
Name: "path"; Description: "{cm:Path}"; GroupDescription: "{cm:More}"
Name: "desktop"; Description: "{cm:Desktop}"; GroupDescription: "{cm:More}"; Flags: unchecked

[Files]
Source: "{#Exe}"; DestDir: "{app}"; DestName: "BoltText.exe"; Flags: ignoreversion
Source: "types.txt"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion
Source: "{#Notices}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{code:Programs}\BoltText"; Filename: "{app}\BoltText.exe"; Comment: "{cm:Comment}"
Name: "{userdesktop}\BoltText"; Filename: "{app}\BoltText.exe"; Comment: "{cm:Comment}"; Tasks: desktop; Check: not IsRehearsal

[Run]
Filename: "{app}\BoltText.exe"; Description: "{cm:LaunchProgram,BoltText}"; Flags: nowait postinstall skipifsilent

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

{ Where what opened a kind of file before BoltText is written down. }
function Before: String;
begin
  Result := Root + '\BoltText\Before';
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

{ One ending with its kind: known to BoltText, and, if it is wanted, opened by it. }
procedure PutType(Kind, Ending: String; Wanted: Boolean);
var
  Now: String;
begin
  Put(Classes + '\Applications\BoltText.exe\SupportedTypes', Ending, '');
  Put(Root + '\BoltText\Capabilities\FileAssociations', Ending, Kind);
  Put(Classes + '\' + Ending + '\OpenWithProgids', Kind, '');
  if not Wanted then
    Exit;
  if not RegQueryStringValue(HKCU, Classes + '\' + Ending, '', Now) then
    Now := '';
  Put(Before, Ending, Now);
  Put(Classes + '\' + Ending, '', Kind);
end;

{ What a kind of file is called, what it looks like and what opens it. The icon is the number of one in the program. }
procedure PutKind(Kind, Title, Icon, Program_: String);
begin
  Put(Classes + '\' + Kind, '', Title);
  Put(Classes + '\' + Kind + '\DefaultIcon', '', Program_ + ',-' + Icon);
  Put(Classes + '\' + Kind + '\shell\open\command', '', '"' + Program_ + '" "%1"');
end;

{ A line of types.txt. Every ending is a kind of its own, for the sake of its icon. }
procedure PutKinds(Line, Program_: String; Texts, Code: Boolean);
var
  Whole, Title, Icon, Ending: String;
  Wanted: Boolean;
begin
  Icon := Take(Line, '|');
  Whole := Take(Icon, ':');
  Title := Take(Line, '|');
  { Until 0.4 there was only the whole kind. Windows still asks for it where somebody has chosen BoltText by hand. }
  PutKind('BoltText.' + Whole, Title, Icon, Program_);
  if (Whole = 'Markdown') or (Whole = 'Text') then
    Wanted := Texts
  else
    Wanted := Code;
  while Line <> '' do
  begin
    Icon := Take(Line, ' ');
    Ending := Take(Icon, ':');
    RegDeleteValue(HKCU, Classes + '\' + Ending + '\OpenWithProgids', 'BoltText.' + Whole);
    PutKind('BoltText' + Ending, Title, Icon, Program_);
    PutType('BoltText' + Ending, Ending, Wanted);
  end;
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
    if RegQueryStringValue(HKCU, Classes + '\' + Endings[I], '', Now) and (Pos('BoltText.', Now) = 1) then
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
  Line, Whole, Word, Name, Ending: String;
begin
  for I := 0 to GetArrayLength(Lines) - 1 do
  begin
    Line := Lines[I];
    if (Line = '') or (Line[1] = '#') then
      Continue;
    Word := Take(Line, '|');
    Whole := 'BoltText.' + Take(Word, ':');
    Take(Line, '|');
    while Line <> '' do
    begin
      Word := Take(Line, ' ');
      Name := Take(Word, ':');
      Ending := Classes + '\' + Name;
      RegDeleteValue(HKCU, Ending + '\OpenWithProgids', Whole);
      RegDeleteValue(HKCU, Ending + '\OpenWithProgids', 'BoltText' + Name);
      { What was made for BoltText goes, unless somebody else has written into it since. }
      RegDeleteKeyIfEmpty(HKCU, Ending + '\OpenWithProgids');
      RegDeleteKeyIfEmpty(HKCU, Ending);
      RegDeleteKeyIncludingSubkeys(HKCU, Classes + '\BoltText' + Name);
    end;
    RegDeleteKeyIncludingSubkeys(HKCU, Classes + '\' + Whole);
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

{ ---- a BoltText that runs, and older installations ---------------------------------------------------------- }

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
function EndBoltText(Program_: String): Boolean;
var
  Code, I: Integer;
begin
  Result := True;
  { In a rehearsal another BoltText may be at work, and it would hear this too. }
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
  if not EndBoltText(Folder + '\BoltText.exe') then
  begin
    Result := CustomMessage('StillRuns');
    Exit;
  end;
  { BoltText first: what it found may have been written by Folio, the name it had before. }
  if not RemoveScripted(Folder, 'BoltText') then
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
  Program_ := ExpandConstant('{app}\BoltText.exe');
  if not LoadStringsFromFile(ExpandConstant('{app}\types.txt'), Lines) then
    RaiseException('types.txt could not be read');
  { An older version may have taken more than is wanted now. }
  GiveBack;
  for I := 0 to GetArrayLength(Lines) - 1 do
    if (Lines[I] <> '') and (Lines[I][1] <> '#') then
      PutKinds(Lines[I], Program_, WizardIsTaskSelected('texts'), WizardIsTaskSelected('code'));

  Put(Classes + '\Applications\BoltText.exe', 'FriendlyAppName', 'BoltText');
  Put(Classes + '\Applications\BoltText.exe\shell\open\command', '', '"' + Program_ + '" "%1"');
  Put(Root + '\BoltText\Capabilities', 'ApplicationName', 'BoltText');
  Put(Root + '\BoltText\Capabilities', 'ApplicationDescription', 'An editor for Markdown and any other text');
  Put(Root + '\BoltText\Capabilities', 'ApplicationIcon', Program_ + ',0');
  Put(Root + '\RegisteredApplications', 'BoltText', Root + '\BoltText\Capabilities');
  Put(Root + '\Microsoft\Windows\CurrentVersion\App Paths\BoltText.exe', '', Program_);
  PutPath(ExpandConstant('{app}'), WizardIsTaskSelected('path'));
end;

{ ---- the way back -------------------------------------------------------------------------------------------- }

function InitializeUninstall: Boolean;
begin
  Result := EndBoltText(ExpandConstant('{app}\BoltText.exe'));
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
  RegDeleteKeyIncludingSubkeys(HKCU, Classes + '\Applications\BoltText.exe');
  RegDeleteKeyIncludingSubkeys(HKCU, Root + '\BoltText');
  RegDeleteValue(HKCU, Root + '\RegisteredApplications', 'BoltText');
  RegDeleteKeyIncludingSubkeys(HKCU, Root + '\Microsoft\Windows\CurrentVersion\App Paths\BoltText.exe');
  RegDeleteValue(HKCU, Root + '\Microsoft\Windows\CurrentVersion\Run', 'BoltText');
  PutPath(ExpandConstant('{app}'), False);
end;
