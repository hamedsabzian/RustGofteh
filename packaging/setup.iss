#define AppVersion "1.1.0"
[Setup]
; Keep the original install ID so upgrades reuse the uninstall entry and folder.
AppId=GoftNegar.Desktop
AppMutex=Local\GoftNegar,Local\RustGofteh
AppName=RustGofteh
AppVersion={#AppVersion}
AppPublisher=RustGofteh
AppPublisherURL=https://github.com/hamedsabzian/RustGofteh
AppSupportURL=https://github.com/hamedsabzian/RustGofteh/issues
DefaultDirName={localappdata}\Programs\RustGofteh
PrivilegesRequired=lowest
MinVersion=10.0
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableWelcomePage=yes
ShowLanguageDialog=yes
LanguageDetectionMethod=none
WizardStyle=modern
#ifdef Only64
ArchitecturesAllowed=x64compatible
OutputBaseFilename=RustGofteh-Setup-x64
#elif defined(Only32)
OutputBaseFilename=RustGofteh-Setup-x86
#else
OutputBaseFilename=RustGofteh-Setup
#endif
OutputDir=..\dist
SetupIconFile=..\app\assets\tinyasr.ico
UninstallDisplayIcon={app}\RustGofteh.exe
Compression=lzma2/normal
SolidCompression=yes
CloseApplications=yes
[Languages]
Name: "fa"; MessagesFile: "..\.build\Farsi.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
[Messages]
fa.ReadyLabel1=راست‌گفته آمادهٔ نصب است. پس از نصب، داخل کادر متن کلیک کنید، دو کلید Alt و Windows را نگه دارید و صحبت کنید.
fa.FinishedLabel=راست‌گفته نصب شد. برای دیکته کلیدهای Alt و Windows را نگه دارید و پس از صحبت رها کنید.
en.ReadyLabel1=RustGofteh is ready to install. Once installed, click a text field and hold Alt + Win to speak.
[Files]
#ifndef Only32
Source: "..\.build\x64\RustGofteh.exe"; DestDir: "{app}"; DestName: "RustGofteh.exe"; Check: IsWin64; Flags: ignoreversion
#endif
#ifdef Only32
Source: "..\.build\x86\RustGofteh.exe"; DestDir: "{app}"; DestName: "RustGofteh.exe"; Flags: ignoreversion
#elif !defined(Only64)
Source: "..\.build\x86\RustGofteh.exe"; DestDir: "{app}"; DestName: "RustGofteh.exe"; Check: not IsWin64; Flags: ignoreversion
#endif
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD_PARTY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\vendor\tinyasr\LICENSE-EXCEPTION.md"; DestDir: "{app}\licenses"; Flags: ignoreversion
[InstallDelete]
Type: files; Name: "{userprograms}\GoftNegar.lnk"; Check: UpgradingOriginal
Type: files; Name: "{userdesktop}\GoftNegar.lnk"; Check: UpgradingOriginal
Type: files; Name: "{app}\GoftNegar.exe"; Check: UpgradingOriginal
[Icons]
Name: "{userprograms}\RustGofteh"; Filename: "{app}\RustGofteh.exe"
Name: "{userdesktop}\RustGofteh"; Filename: "{app}\RustGofteh.exe"; Check: not WizardSilent
[Run]
Filename: "{app}\RustGofteh.exe"; Description: "{cm:LaunchProgram,RustGofteh}"; Flags: postinstall nowait skipifsilent
[UninstallRun]
Filename: "{app}\RustGofteh.exe"; Parameters: "--stop"; Flags: runhidden waituntilterminated; RunOnceId: StopGoftNegar
[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "RustGofteh"; Flags: uninsdeletevalue dontcreatekey

[Code]
const
  StartupKey = 'Software\Microsoft\Windows\CurrentVersion\Run';

function UpgradingOriginal: Boolean;
begin
  Result := FileExists(ExpandConstant('{app}\GoftNegar.exe'));
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  PreviousCommand: String;
begin
  if CurStep <> ssPostInstall then Exit;
  if RegQueryStringValue(HKCU, StartupKey, 'GoftNegar', PreviousCommand) then
    if CompareText(PreviousCommand, ExpandConstant('"{app}\GoftNegar.exe" --background')) = 0 then
      if RegWriteStringValue(HKCU, StartupKey, 'RustGofteh', ExpandConstant('"{app}\RustGofteh.exe" --background')) then
        RegDeleteValue(HKCU, StartupKey, 'GoftNegar');
end;
