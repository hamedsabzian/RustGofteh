#define AppVersion "1.0.0"
[Setup]
AppId=GoftNegar.Desktop
AppName=GoftNegar
AppVersion={#AppVersion}
AppPublisher=GoftNegar
AppPublisherURL=https://github.com/hamedsabzian/goftnegar
AppSupportURL=https://github.com/hamedsabzian/goftnegar/issues
DefaultDirName={localappdata}\Programs\GoftNegar
PrivilegesRequired=lowest
MinVersion=10.0
DisableProgramGroupPage=yes
DisableDirPage=yes
DisableWelcomePage=yes
ShowLanguageDialog=yes
LanguageDetectionMethod=none
WizardStyle=modern
OutputBaseFilename=GoftNegar-Setup
OutputDir=..\dist
SetupIconFile=..\app\assets\tinyasr.ico
UninstallDisplayIcon={app}\GoftNegar.exe
Compression=lzma2/normal
SolidCompression=yes
CloseApplications=yes
[Languages]
Name: "fa"; MessagesFile: "..\.build\Farsi.isl"
Name: "en"; MessagesFile: "compiler:Default.isl"
[Messages]
fa.ReadyLabel1=گفت‌نگار آمادهٔ نصب است. پس از نصب، داخل کادر متن کلیک کنید، دو کلید Alt و Windows را نگه دارید و صحبت کنید.
fa.FinishedLabel=گفت‌نگار نصب شد. برای دیکته کلیدهای Alt و Windows را نگه دارید و پس از صحبت رها کنید.
en.ReadyLabel1=GoftNegar is ready to install. Once installed, click a text field and hold Alt + Win to speak.
[Files]
Source: "..\.build\x64\goftnegar.exe"; DestDir: "{app}"; DestName: "GoftNegar.exe"; Check: IsWin64; Flags: ignoreversion
Source: "..\.build\x86\goftnegar.exe"; DestDir: "{app}"; DestName: "GoftNegar.exe"; Check: not IsWin64; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\THIRD_PARTY.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\licenses\*"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "..\vendor\tinyasr\LICENSE-EXCEPTION.md"; DestDir: "{app}\licenses"; Flags: ignoreversion
[Icons]
Name: "{userprograms}\GoftNegar"; Filename: "{app}\GoftNegar.exe"
Name: "{userdesktop}\GoftNegar"; Filename: "{app}\GoftNegar.exe"; Check: not WizardSilent
[Run]
Filename: "{app}\GoftNegar.exe"; Description: "{cm:LaunchProgram,GoftNegar}"; Flags: postinstall nowait skipifsilent
[UninstallRun]
Filename: "{app}\GoftNegar.exe"; Parameters: "--stop"; Flags: runhidden waituntilterminated; RunOnceId: StopGoftNegar
[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueName: "GoftNegar"; Flags: uninsdeletevalue dontcreatekey
