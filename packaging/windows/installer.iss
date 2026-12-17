; Inno Setup script for Clash Verge GP (Windows x64)
; Build steps:
;   1. .\scripts\fetch-core.ps1
;   2. cargo build --release
;   3. iscc packaging\windows\installer.iss

[Setup]
AppName=Clash Verge GP
AppVersion=0.1.0
AppPublisher=Clash Verge GP
DefaultDirName={autopf}\ClashVergeGP
DefaultGroupName=Clash Verge GP
OutputDir=..\..\dist
OutputBaseFilename=ClashVergeGP-0.1.0-x64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
SetupIconFile=..\..\assets\app.ico
PrivilegesRequired=lowest

[Files]
Source: "..\..\target\release\clash-verge-gp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\resources\mihomo.exe"; DestDir: "{app}\resources"; Flags: ignoreversion
Source: "..\..\resources\*.metadb"; DestDir: "{app}\resources"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\..\resources\*.dat"; DestDir: "{app}\resources"; Flags: ignoreversion skipifsourcedoesntexist
Source: "..\..\resources\*.mmdb"; DestDir: "{app}\resources"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{group}\Clash Verge GP"; Filename: "{app}\clash-verge-gp.exe"
Name: "{autodesktop}\Clash Verge GP"; Filename: "{app}\clash-verge-gp.exe"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加任务:"

[Run]
Filename: "{app}\clash-verge-gp.exe"; Description: "立即启动 Clash Verge GP"; Flags: nowait postinstall skipifsilent
