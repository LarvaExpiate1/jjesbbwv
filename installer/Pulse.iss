#define Version "1.0.0"
[Setup]
AppId={{D13052B5-B61B-4D76-A730-5AF60F428182}
AppName=Pulse
AppVersion={#Version}
AppVerName=Pulse {#Version}
AppPublisher=LarvaExpiate1
AppPublisherURL=https://github.com/LarvaExpiate1/jjesbbwv
AppUpdatesURL=https://github.com/LarvaExpiate1/jjesbbwv/releases
DefaultDirName={localappdata}\Programs\Pulse
DefaultGroupName=Pulse
DisableProgramGroupPage=yes
DisableDirPage=auto
DisableWelcomePage=no
UsePreviousAppDir=yes
UsePreviousTasks=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.22000
AppMutex=Local\Pulse.Tray.1
CloseApplications=no
UninstallDisplayName=Pulse
UninstallDisplayIcon={app}\Pulse.exe
SetupIconFile=..\pulse.ico
VersionInfoVersion={#Version}.0
VersionInfoDescription=Pulse Setup
OutputDir=..\out
OutputBaseFilename=PulseSetup
WizardStyle=modern dynamic
Compression=lzma2
SolidCompression=yes
SetupLogging=no
ChangesAssociations=no
[Languages]
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"
[Messages]
russian.SetupAppRunningError=Pulse уже запущен. Нажмите правой кнопкой на значок Pulse у часов и выберите «Выйти». Затем нажмите «ОК».
russian.UninstallAppRunningError=Перед удалением закройте Pulse через меню у часов, выбрав «Выйти». Затем нажмите «ОК».
[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; Flags: unchecked
[Files]
Source: "..\out\Pulse.exe"; DestDir: "{app}"; Flags: ignoreversion
[Icons]
Name: "{userprograms}\Pulse"; Filename: "{app}\Pulse.exe"; WorkingDir: "{app}"
Name: "{userdesktop}\Pulse"; Filename: "{app}\Pulse.exe"; WorkingDir: "{app}"; Tasks: desktopicon
[Run]
Filename: "{app}\Pulse.exe"; Description: "{cm:LaunchProgram,Pulse}"; Flags: nowait postinstall skipifsilent
[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  PrefKey = 'Software\PulseTray';

function StartupCommand: String;
begin
  Result := '"' + ExpandConstant('{app}\Pulse.exe') + '" --tray';
end;

procedure CurStepChanged(Step: TSetupStep);
var
  Command, FileName: String;
begin
  // Only migrate an existing Pulse tray startup command. Never enable it by default.
  if Step <> ssPostInstall then Exit;
  if not RegQueryStringValue(HKCU, RunKey, 'PulseTray', Command) then Exit;
  if Length(Command) < 11 then Exit;
  if (Command[1] <> '"') or (CompareText(Copy(Command, Length(Command)-7, 8), '" --tray') <> 0) then Exit;
  FileName := ExtractFileName(Copy(Command, 2, Length(Command)-9));
  if (CompareText(FileName, 'Pulse.exe') = 0) or
    ((CompareText(Copy(FileName, 1, 7), 'Pulse (') = 0) and
     (CompareText(Copy(FileName, Length(FileName)-4, 5), ').exe') = 0)) then
    RegWriteStringValue(HKCU, RunKey, 'PulseTray', StartupCommand);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Command: String;
begin
  if Step <> usUninstall then Exit;
  if RegQueryStringValue(HKCU, RunKey, 'PulseTray', Command) then
    if CompareText(Command, StartupCommand) = 0 then
      RegDeleteValue(HKCU, RunKey, 'PulseTray');
  RegDeleteValue(HKCU, PrefKey, 'Options');
  RegDeleteKeyIfEmpty(HKCU, PrefKey);
end;
