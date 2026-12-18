; Inno Setup script (UI-14): per-user install without administrator rights, a Start menu entry, an uninstaller.
; otfft-bench.exe is the window program (no console window); otfft-bench-cli.exe is the same command line as a
; console program, for scripts (D78).
; Built by packaging/windows/make-installer.ps1, which passes /DAppVersion, /DSourceDir and /DOutputName.
#ifndef AppVersion
  #error "pass /DAppVersion=x.y.z"
#endif
#ifndef SourceDir
  #error "pass /DSourceDir=the folder with otfft-bench.exe, LICENSE and THIRD-PARTY-LICENSES.txt"
#endif
#ifndef OutputName
  #define OutputName "otfft-bench-setup"
#endif

[Setup]
AppId={{B4D3C7B2-6B1F-4A53-9E55-0F3C1D6A2E71}
AppName=otfft-bench
AppVersion={#AppVersion}
AppPublisher=otfft-rs
DefaultDirName={autopf}\otfft-bench
DefaultGroupName=otfft-bench
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
LicenseFile={#SourceDir}\LICENSE
OutputDir={#SourceDir}\..
OutputBaseFilename={#OutputName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
UninstallDisplayName=otfft-bench
UninstallDisplayIcon={app}\otfft-bench.exe
; the installer's own icon (D93); the program has it built in (bench-app/build.rs)
SetupIconFile=..\icons\otfft-bench.ico

[Files]
Source: "{#SourceDir}\otfft-bench.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\otfft-bench-cli.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\THIRD-PARTY-LICENSES.txt"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\otfft-bench"; Filename: "{app}\otfft-bench.exe"
Name: "{group}\Uninstall otfft-bench"; Filename: "{uninstallexe}"

[Run]
Filename: "{app}\otfft-bench.exe"; Description: "Start otfft-bench"; Flags: nowait postinstall skipifsilent
