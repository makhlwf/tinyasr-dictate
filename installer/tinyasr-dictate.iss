; Inno Setup script for tinyasr-dictate.
; A per-user install, no administrator needed, using the exe the build produced.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif

[Setup]
AppId={{7F1C6B2E-3B4A-4C58-9E1D-9B6C2A5D4E11}
AppName=tinyasr-dictate
AppVersion={#AppVersion}
AppPublisher=makhlwf
DefaultDirName={localappdata}\Programs\tinyasr-dictate
DefaultGroupName=tinyasr-dictate
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
OutputDir=..\dist-installer
OutputBaseFilename=tinyasr-dictate-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ArchitecturesInstallIn64BitMode=x64compatible
UninstallDisplayName=tinyasr-dictate
UninstallDisplayIcon={app}\tinyasr-dictate.exe

[Tasks]
Name: "startup"; Description: "Start tinyasr-dictate when I sign in, so the hotkey is always ready"; Flags: unchecked

[Files]
Source: "..\dist\tinyasr-dictate.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\tinyasr-dictate"; Filename: "{app}\tinyasr-dictate.exe"
Name: "{group}\Uninstall tinyasr-dictate"; Filename: "{uninstallexe}"
Name: "{userstartup}\tinyasr-dictate"; Filename: "{app}\tinyasr-dictate.exe"; Tasks: startup

[Run]
Filename: "{app}\tinyasr-dictate.exe"; Description: "Start tinyasr-dictate now"; Flags: nowait postinstall skipifsilent
