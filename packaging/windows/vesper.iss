; Installer for Vesper on Windows (Inno Setup 6, https://jrsoftware.org).
; First build the program folder with packaging/windows/build.sh (MSYS2),
; then open this file in Inno Setup and press Compile.
; The installer goes to dist/, it installs for the current user only (no
; administrator needed).

#define AppName "Vesper"
#define AppVersion "0.2.0"

[Setup]
AppId={{6F1C2B3A-4D5E-4F60-8A7B-9C0D1E2F3A4B}
AppName={#AppName}
AppVersion={#AppVersion}
DefaultDirName={localappdata}\Programs\{#AppName}
DefaultGroupName={#AppName}
PrivilegesRequired=lowest
OutputDir=..\..\dist
OutputBaseFilename=vesper-{#AppVersion}-setup
SetupIconFile=vesper.ico
UninstallDisplayIcon={app}\vesper.ico
LicenseFile=..\..\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes

[Files]
Source: "..\..\dist\vesper\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion
Source: "vesper.ico"; DestDir: "{app}"

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\bin\vesper.exe"; IconFilename: "{app}\vesper.ico"
Name: "{userdesktop}\{#AppName}"; Filename: "{app}\bin\vesper.exe"; IconFilename: "{app}\vesper.ico"; Tasks: desktopicon

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; Flags: unchecked
Name: "openrnote"; Description: "Import .rnote notes (Rnote) when opened"; Flags: unchecked

[Registry]
; Vesper notes (.vspr) open in Vesper.
Root: HKCU; Subkey: "Software\Classes\.vspr"; ValueType: string; ValueData: "vesper.note"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.vspr"; ValueType: string; ValueName: "Content Type"; ValueData: "application/x-vesper-note"; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\vesper.note"; ValueType: string; ValueData: "Vesper note"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\vesper.note\DefaultIcon"; ValueType: string; ValueData: "{app}\vesper.ico"
Root: HKCU; Subkey: "Software\Classes\vesper.note\shell\open\command"; ValueType: string; ValueData: """{app}\bin\vesper.exe"" ""%1"""
; .rnote files (Rnote) are imported by Vesper (if chosen).
Root: HKCU; Subkey: "Software\Classes\.rnote"; ValueType: string; ValueData: "vesper.rnote"; Flags: uninsdeletevalue; Tasks: openrnote
Root: HKCU; Subkey: "Software\Classes\vesper.rnote"; ValueType: string; ValueData: "Rnote note"; Flags: uninsdeletekey; Tasks: openrnote
Root: HKCU; Subkey: "Software\Classes\vesper.rnote\DefaultIcon"; ValueType: string; ValueData: "{app}\vesper.ico"; Tasks: openrnote
Root: HKCU; Subkey: "Software\Classes\vesper.rnote\shell\open\command"; ValueType: string; ValueData: """{app}\bin\vesper.exe"" ""%1"""; Tasks: openrnote

[Run]
Filename: "{app}\bin\vesper.exe"; Description: "Start Vesper"; Flags: nowait postinstall skipifsilent
