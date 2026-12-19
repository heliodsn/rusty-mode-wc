; Script de instalação Inno Setup 6 para o Rise Mode Display (rusty-mode-wc)
; Compilação manual:
;   ISCC.exe /DMyAppVersion=0.1.0 installer\rusty-mode-wc.iss

#ifndef MyAppVersion
  #define MyAppVersion "0.1.0"
#endif

#define MyAppName "Rise Mode Display (rusty-mode-wc)"
#define MyAppShortName "Rise Mode Display"
#define MyAppPublisher "Helio dos Santos Neto"
#define MyAppURL "https://github.com/heliodsn/rusty-mode-wc"
#define MyAppExeName "rusty-mode-wc-gui.exe"
#define MyAppGuid "{7B6E8C3A-4E12-4F5A-9D2B-1A8E3C6F9D41}"

[Setup]
AppId={{7B6E8C3A-4E12-4F5A-9D2B-1A8E3C6F9D41}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppShortName} v{#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}/releases
DefaultDirName={autopf}\rusty-mode-wc
DefaultGroupName={#MyAppShortName}
AllowNoIcons=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
AppMutex=RustyModeWcGuiMutex
CloseApplications=force
RestartApplications=no
OutputDir=..\dist
OutputBaseFilename=rusty-mode-wc-setup-{#MyAppVersion}
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
DisableProgramGroupPage=yes
ChangesAssociations=yes

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\rusty-mode-wc-gui.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\rusty-mode-wc.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\config.toml.example"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\modules\AMDFamily17.bin"; DestDir: "{app}\modules"; Flags: ignoreversion
Source: "..\modules\IntelMSR.bin"; DestDir: "{app}\modules"; Flags: ignoreversion
Source: "..\modules\COPYING"; DestDir: "{app}\modules"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppShortName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"
Name: "{group}\Desinstalar {#MyAppShortName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppShortName}"; Filename: "{app}\{#MyAppExeName}"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{sys}\cmd.exe"; Parameters: "/c winget install --id namazso.PawnIO --accept-source-agreements --accept-package-agreements & pause"; Description: "Instalar driver assinado PawnIO via winget (necessário para Temperatura da CPU)"; Flags: postinstall nowait shellexec skipifsilent unchecked; Check: not IsPawnIoInstalled
Filename: "{app}\{#MyAppExeName}"; Description: "Iniciar o {#MyAppShortName}"; Flags: nowait postinstall skipifsilent

[Code]
const
  UNINST_KEY = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{7B6E8C3A-4E12-4F5A-9D2B-1A8E3C6F9D41}_is1';
  RUN_KEY = 'Software\Microsoft\Windows\CurrentVersion\Run';
  APP_MUTEX_NAME = 'RustyModeWcGuiMutex';
  AUTOSTART_NAME = 'rusty-mode-wc';

function IsPawnIoInstalled(): Boolean;
begin
  Result :=
    FileExists(ExpandConstant('{commonpf64}\PawnIO\PawnIOLib.dll')) or
    FileExists(ExpandConstant('{commonpf}\PawnIO\PawnIOLib.dll'));
end;

procedure CloseRunningApp();
var
  ResultCode: Integer;
begin
  if CheckForMutexes(APP_MUTEX_NAME) then
  begin
    Exec(ExpandConstant('{sys}\taskkill.exe'), '/IM rusty-mode-wc-gui.exe /F', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Sleep(400);
  end;
end;

function GetExistingInstall(var UninstallStr, InstalledVer: String): Boolean;
begin
  UninstallStr := '';
  InstalledVer := '';
  Result := False;

  if RegQueryStringValue(HKLM, UNINST_KEY, 'UninstallString', UninstallStr) then
  begin
    RegQueryStringValue(HKLM, UNINST_KEY, 'DisplayVersion', InstalledVer);
    Result := (UninstallStr <> '');
  end
  else if RegQueryStringValue(HKCU, UNINST_KEY, 'UninstallString', UninstallStr) then
  begin
    RegQueryStringValue(HKCU, UNINST_KEY, 'DisplayVersion', InstalledVer);
    Result := (UninstallStr <> '');
  end;

  if InstalledVer = '' then
    InstalledVer := 'desconhecida';
end;

function InitializeSetup(): Boolean;
var
  UninstallStr: String;
  InstalledVer: String;
  ButtonLabels: TArrayOfString;
  Choice: Integer;
  ResultCode: Integer;
begin
  Result := True;

  if WizardSilent then
  begin
    CloseRunningApp();
    Exit;
  end;

  if GetExistingInstall(UninstallStr, InstalledVer) then
  begin
    SetArrayLength(ButtonLabels, 3);
    ButtonLabels[0] := 'Atualizar / Reinstalar';
    ButtonLabels[1] := 'Desinstalar';
    ButtonLabels[2] := 'Cancelar';

    Choice := TaskDialogMsgBox(
      'O {#MyAppShortName} já está instalado (v' + InstalledVer + ')',
      'Este instalador contém a versão {#MyAppVersion}.' + #13#10 +
      'Ao atualizar ou reinstalar, suas configurações salvas em %APPDATA%\rusty-mode-wc serão preservadas.' + #13#10#13#10 +
      'Escolha o que deseja fazer:',
      mbInformation,
      MB_YESNOCANCEL,
      ButtonLabels,
      0
    );

    case Choice of
      IDYES:
        begin
          CloseRunningApp();
          Result := True;
        end;
      IDNO:
        begin
          CloseRunningApp();
          UninstallStr := RemoveQuotes(UninstallStr);
          if not Exec(UninstallStr, '', '', SW_SHOWNORMAL, ewWaitUntilTerminated, ResultCode) then
            MsgBox('Não foi possível iniciar o desinstalador (' + SysErrorMessage(ResultCode) + ').', mbError, MB_OK);
          Result := False;
        end;
      else
        Result := False;
    end;
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    // Solicita ao Windows Explorer a atualização do cache de ícones após instalação/upgrade
    Exec(ExpandConstant('{sys}\ie4uinit.exe'), '-show', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ResultCode: Integer;
  AppDataDir: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    CloseRunningApp();
    RegDeleteValue(HKEY_CURRENT_USER, RUN_KEY, AUTOSTART_NAME);
    Exec(ExpandConstant('{sys}\schtasks.exe'), '/Delete /F /TN "' + AUTOSTART_NAME + '"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end
  else if CurUninstallStep = usPostUninstall then
  begin
    AppDataDir := ExpandConstant('{userappdata}\rusty-mode-wc');
    if DirExists(AppDataDir) and (not UninstallSilent) then
    begin
      if MsgBox(
        'Deseja remover também o arquivo de configuração salvo em:' + #13#10 + AppDataDir + '?',
        mbConfirmation,
        MB_YESNO
      ) = IDYES then
      begin
        DelTree(AppDataDir, True, True, True);
      end;
    end;
  end;
end;
