#define AppName "SubLoader"
#ifndef AppVersion
  #error AppVersion must be supplied by installer/build.ps1
#endif
#define AppPublisher "SubLoader contributors"
#define AppURL "https://github.com/hocineND/SubLoader"
[Setup]
AppId={{67D0E7A8-5BB6-4D05-A1F6-A2642552CF8A}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL={#AppURL}
AppSupportURL={#AppURL}/issues
AppUpdatesURL={#AppURL}/releases
DefaultDirName={localappdata}\Programs\SubLoader
DefaultGroupName=SubLoader
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=SubLoader-v{#AppVersion}-Setup-x64
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\assets\app\SubLoader.ico
UninstallDisplayIcon={app}\subloader.exe
CloseApplications=yes
RestartApplications=no
LicenseFile=..\LICENSE
VersionInfoVersion={#AppVersion}.0
VersionInfoDescription=SubLoader Windows Setup
VersionInfoProductName=SubLoader
VersionInfoProductVersion={#AppVersion}.0
[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked
[Files]
Source: "..\target\release\subloader.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
[Icons]
Name: "{autoprograms}\SubLoader"; Filename: "{app}\subloader.exe"
Name: "{autodesktop}\SubLoader"; Filename: "{app}\subloader.exe"; Tasks: desktopicon
[Run]
Filename: "{app}\subloader.exe"; Description: "Launch SubLoader"; Flags: nowait postinstall skipifsilent
; Do not remove %APPDATA%\SubLoader, credentials, downloaded subtitles or user databases.
