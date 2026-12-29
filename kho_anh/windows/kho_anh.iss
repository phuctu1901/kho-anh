; Inno Setup 6 script for Kho Anh (Windows x64) with bundled ONNX AI models (SigLIP2 + buffalo_l).
; Build via `kho_anh/windows/build_windows.ps1` or:
;   ISCC.exe /DStageDir="C:\path\to\stage" /DOutDir="C:\path\to\dist" kho_anh\windows\kho_anh.iss

#ifndef AppVersion
  #define AppVersion "0.1.0"
#endif
#ifndef StageDir
  #define StageDir "..\..\target\windows-stage"
#endif
#ifndef OutDir
  #define OutDir "..\..\dist"
#endif

[Setup]
AppId={{8D6B4A72-5C3E-4E91-9B18-7F24C1A0E914}
AppName=Kho Ảnh
AppVersion={#AppVersion}
AppVerName=Kho Ảnh {#AppVersion}
AppPublisher=Kho Ảnh
DefaultDirName={autopf}\Kho Ảnh
DefaultGroupName=Kho Ảnh
AllowNoIcons=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
OutputDir={#OutDir}
OutputBaseFilename=KhoAnh-Setup-{#AppVersion}-x64-full-ai
SetupIconFile=..\icons\icon.ico
UninstallDisplayIcon={app}\kho_anh.exe
UninstallDisplayName=Kho Ảnh
Compression=lzma2/fast
SolidCompression=no
WizardStyle=modern
CloseApplications=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Files]
Source: "{#StageDir}\kho_anh.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#StageDir}\*.dll"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#StageDir}\ffmpeg.exe"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#StageDir}\ffprobe.exe"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist
Source: "{#StageDir}\models\*"; DestDir: "{app}\models"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{group}\Kho Ảnh"; Filename: "{app}\kho_anh.exe"
Name: "{autodesktop}\Kho Ảnh"; Filename: "{app}\kho_anh.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\kho_anh.exe"; Description: "{cm:LaunchProgram,Kho Ảnh}"; Flags: nowait postinstall skipifsilent
