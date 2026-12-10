#ifndef AppVersion
  #error AppVersion must be supplied by package.py
#endif
[Setup]
AppId=in.swaralaya.native
AppName=Swaralaya
AppVersion={#AppVersion}
AppPublisher=Madhur Sikarwar
DefaultDirName={localappdata}\Programs\Swaralaya Native
DefaultGroupName=Swaralaya
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\..\release
OutputBaseFilename=Swaralaya-Setup-{#AppVersion}-windows-x64
SetupIconFile=..\icons\icon.ico
UninstallDisplayIcon={app}\swaralaya.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
[Files]
Source: "..\target\release\swaralaya.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\*"; DestDir: "{app}\assets"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "..\fonts\OFL*.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion
[Icons]
Name: "{group}\Swaralaya"; Filename: "{app}\swaralaya.exe"
Name: "{autodesktop}\Swaralaya"; Filename: "{app}\swaralaya.exe"
