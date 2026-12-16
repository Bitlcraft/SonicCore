; SonicCore Inno Setup 6 Installer & Uninstaller Script
; Build with: "C:\Program Files (x86)\Inno Setup 6\ISCC.exe" /DAppVersion=0.1.0 installer\SonicCore.iss

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif

#define AppName "SonicCore"
#define AppPublisher "Bitlcraft"
#define AppURL "https://github.com/Bitlcraft/SonicCore"
#define AppExeName "soniccore-ui.exe"
#define SvcExeName "soniccore-service.exe"

[Setup]
AppId={{8D6B9F32-6F1C-4B2C-A9E4-472B0F1A6C51}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} v{#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
UsedUserAreasWarning=no
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=SonicCore-Setup-v{#AppVersion}-x64
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern dark
CloseApplications=force
CloseApplicationsFilter=*.exe
RestartApplications=no
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName} — Native Audio Studio

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"; InfoBeforeFile: "notice-en.txt"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"; InfoBeforeFile: "notice-ru.txt"
Name: "ukrainian"; MessagesFile: "compiler:Languages\Ukrainian.isl"; InfoBeforeFile: "notice-uk.txt"
Name: "german"; MessagesFile: "compiler:Languages\German.isl"; InfoBeforeFile: "notice-de.txt"

[CustomMessages]
english.TaskDriver=Install Virtual Audio Driver & Windows Service (enables Test Signing; anti-cheats may complain)
russian.TaskDriver=Установить аудиодрайвер SonicCoreVad и службу (временная подпись / Test Signing — возможны жалобы античитов)
ukrainian.TaskDriver=Встановити аудіодрайвер SonicCoreVad і службу (тимчасовий підпис / Test Signing — можливі попередження античитів)
german.TaskDriver=Virtuellen Audiotreiber & Dienst installieren (Test Signing aktivieren; Anti-Cheat-Hinweise möglich)
english.TaskAutostart=Launch SonicCore minimized to system tray on Windows startup
russian.TaskAutostart=Запускать SonicCore в системном трее при старте Windows
ukrainian.TaskAutostart=Запускати SonicCore у системному треї під час старту Windows
german.TaskAutostart=SonicCore beim Windows-Start minimiert im Tray starten
english.TaskDesktop=Create a Desktop shortcut
russian.TaskDesktop=Создать ярлык на рабочем столе
ukrainian.TaskDesktop=Створити ярлик на робочому столі
german.TaskDesktop=Desktop-Verknüpfung erstellen
english.LaunchApp=Launch SonicCore now
russian.LaunchApp=Запустить SonicCore сейчас
ukrainian.LaunchApp=Запустити SonicCore зараз
german.LaunchApp=SonicCore jetzt starten
english.UninstConfirmConfig=Do you also want to delete saved SonicCore presets and configuration files (%ProgramData%\SonicCore)?
russian.UninstConfirmConfig=Удалить также сохранённые настройки и пресеты SonicCore (%ProgramData%\SonicCore)?
ukrainian.UninstConfirmConfig=Видалити також збережені налаштування та пресети SonicCore (%ProgramData%\SonicCore)?
german.UninstConfirmConfig=Möchten Sie auch gespeicherte SonicCore-Presets und Einstellungen löschen (%ProgramData%\SonicCore)?
english.UninstConfirmTestSign=Windows Test Signing mode is currently enabled. Turn Test Signing OFF now? (Requires reboot to hide the Test Mode watermark; keep ON if other test-signed drivers use it.)
russian.UninstConfirmTestSign=В Windows сейчас включён тестовый режим (Test Signing). Отключить его? (Уберёт надпись «Тестовый режим» после перезагрузки; оставьте включённым, если он нужен другим драйверам.)
ukrainian.UninstConfirmTestSign=У Windows зараз увімкнено Тестовий режим (Test Signing). Вимкнути його? (Прибере напис «Тестовий режим» після перезавантаження; залиште увімкненим, якщо він потрібен іншим драйверам.)
german.UninstConfirmTestSign=Der Windows-Testmodus (Test Signing) ist aktiviert. Jetzt deaktivieren? (Entfernt das Wasserzeichen nach einem Neustart.)
english.DriverFailMsg=SonicCore driver/service setup returned exit code %1. Check Secure Boot settings or run scripts\install-all.ps1 as Administrator.
russian.DriverFailMsg=Установка драйвера/службы завершилась с кодом %1. Проверьте, отключён ли Secure Boot в BIOS/UEFI, либо запустите scripts\install-all.ps1 от имени Администратора.
ukrainian.DriverFailMsg=Встановлення драйвера/служби завершилося з кодом %1. Перевірте налаштування Secure Boot у BIOS/UEFI або запустіть scripts\install-all.ps1 від імені Адміністратора.
german.DriverFailMsg=Die Treiber-/Dienstinstallation wurde mit Code %1 beendet. Prüfen Sie Secure Boot im UEFI/BIOS oder führen Sie scripts\install-all.ps1 als Administrator aus.

[Tasks]
Name: "installdriver"; Description: "{cm:TaskDriver}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "{cm:TaskAutostart}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "desktopicon"; Description: "{cm:TaskDesktop}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\x86_64-pc-windows-msvc\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\x86_64-pc-windows-msvc\release\{#SvcExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\driver\x64\package\SonicCoreVad.inf"; DestDir: "{app}\driver"; Flags: ignoreversion
Source: "..\target\driver\x64\package\SonicCoreVad.sys"; DestDir: "{app}\driver"; Flags: ignoreversion
Source: "..\target\driver\x64\package\soniccorevad.cat"; DestDir: "{app}\driver"; Flags: ignoreversion
Source: "..\target\driver\x64\SonicCoreTestCert.cer"; DestDir: "{app}\driver"; Flags: ignoreversion
Source: "..\scripts\install-all.ps1"; DestDir: "{app}\scripts"; Flags: ignoreversion
Source: "..\scripts\uninstall-all.ps1"; DestDir: "{app}\scripts"; Flags: ignoreversion
Source: "..\scripts\download-models.ps1"; DestDir: "{app}\scripts"; Flags: ignoreversion
Source: "..\assets\models\onnxruntime.dll"; DestDir: "{commonappdata}\SonicCore\models"; Flags: ignoreversion skipifsourcedoesntexist onlyifdoesntexist
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README*.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExeName}"
Name: "{group}\{cm:UninstallProgram,{#AppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "SonicCoreUI"; ValueData: """{app}\{#AppExeName}"" --tray"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchApp}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: filesandordirs; Name: "{app}\driver"
Type: filesandordirs; Name: "{app}\scripts"
Type: files; Name: "{app}\{#AppExeName}"
Type: files; Name: "{app}\{#SvcExeName}"
Type: dirifempty; Name: "{app}"

[Code]
var
  InstallNeedsReboot: Boolean;
  UninstallNeedsReboot: Boolean;

function IsTestSigningEnabled(): Boolean;
var
  TmpOut: String;
  ResultCode: Integer;
  Lines: TArrayOfString;
  I: Integer;
begin
  Result := False;
  TmpOut := ExpandConstant('{tmp}\bcd_check.txt');
  if Exec('cmd.exe', '/c bcdedit /enum "{current}" > "' + TmpOut + '"', '', SW_HIDE, ewWaitUntilTerminated, ResultCode) then
  begin
    if LoadStringsFromFile(TmpOut, Lines) then
    begin
      for I := 0 to GetArrayLength(Lines) - 1 do
      begin
        if (Pos('testsigning', LowerCase(Lines[I])) > 0) and (Pos('yes', LowerCase(Lines[I])) > 0) then
        begin
          Result := True;
          Break;
        end;
      end;
    end;
    DeleteFile(TmpOut);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ResultCode: Integer;
  PsArgs: String;
begin
  if (CurStep = ssInstall) then
  begin
    Exec('taskkill.exe', '/F /IM soniccore-ui.exe', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Exec('sc.exe', 'stop SonicCoreSvc', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
    Sleep(300);
  end
  else if (CurStep = ssPostInstall) and WizardIsTaskSelected('installdriver') then
  begin
    PsArgs := '-NoProfile -ExecutionPolicy Bypass -File "' + ExpandConstant('{app}\scripts\install-all.ps1') +
              '" -SkipBuild -InstalledRoot "' + ExpandConstant('{app}') + '"';
    if Exec('powershell.exe', PsArgs, ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, ResultCode) then
    begin
      if ResultCode = 3010 then
        InstallNeedsReboot := True
      else if ResultCode <> 0 then
        MsgBox(FmtMessage(CustomMessage('DriverFailMsg'), [IntToStr(ResultCode)]), mbError, MB_OK);
    end;
  end;
end;

function NeedRestart(): Boolean;
begin
  Result := InstallNeedsReboot;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ResultCode: Integer;
  RemoveCfg: Boolean;
  DisableTs: Boolean;
  PsArgs: String;
begin
  if CurUninstallStep = usUninstall then
  begin
    RemoveCfg := False;
    DisableTs := False;
    if not UninstallSilent then
    begin
      RemoveCfg := (MsgBox(CustomMessage('UninstConfirmConfig'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES);
      if IsTestSigningEnabled() then
      begin
        DisableTs := (MsgBox(CustomMessage('UninstConfirmTestSign'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES);
      end;
    end;

    PsArgs := '-NoProfile -ExecutionPolicy Bypass -File "' + ExpandConstant('{app}\scripts\uninstall-all.ps1') + '" -KeepFiles';
    if RemoveCfg then
      PsArgs := PsArgs + ' -RemoveConfig';
    if DisableTs then
    begin
      PsArgs := PsArgs + ' -DisableTestSigning';
      UninstallNeedsReboot := True;
    end;

    Exec('powershell.exe', PsArgs, ExpandConstant('{app}'), SW_HIDE, ewWaitUntilTerminated, ResultCode);
  end;
end;

function UninstallNeedRestart(): Boolean;
begin
  Result := UninstallNeedsReboot;
end;
