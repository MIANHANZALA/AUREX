#define AppName "AUREX"
#define AppVersion "1.0.0"
#define AppPublisher "AUREX Contributors"
#define HostName "com.aurex.downloader"

[Setup]
AppId={{D95B5C7E-820B-44B4-8AF6-74D5D0A10A34}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher={#AppPublisher}
AppPublisherURL=https://github.com/MIANHANZALA/AUREX
AppSupportURL=https://github.com/MIANHANZALA/AUREX/issues
AppUpdatesURL=https://github.com/MIANHANZALA/AUREX/releases
DefaultDirName={localappdata}\Programs\AUREX
DefaultGroupName=AUREX
LicenseFile=..\LICENSE
OutputDir=..\dist
OutputBaseFilename=AUREX-Setup-1.0.0
ArchitecturesInstallIn64BitMode=x64compatible
SetupIconFile=..\assets\brand\aurex-icon.ico
UninstallDisplayIcon={app}\aurex.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=lowest

[Tasks]
Name: "desktopicon"; Description: "Create a desktop shortcut"; GroupDescription: "Additional shortcuts:"; Flags: unchecked

[Files]
Source: "..\target\release\aurex.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\aurex-native-host.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\brand\aurex-icon.ico"; DestDir: "{app}\assets\brand"; Flags: ignoreversion
; Canonical Native Messaging manifest stored under %APPDATA%\AUREX so installer and desktop app share one file.
Source: "native-host-manifest.template.json"; DestDir: "{userappdata}\AUREX"; DestName: "{#HostName}.json"; Flags: ignoreversion

[Icons]
Name: "{group}\AUREX"; Filename: "{app}\aurex.exe"
Name: "{autodesktop}\AUREX"; Filename: "{app}\aurex.exe"; Tasks: desktopicon

; Chromium Native Messaging registration (current user) pointing to the canonical manifest.
[Registry]
Root: HKCU; Subkey: "Software\Google\Chrome\NativeMessagingHosts\{#HostName}"; ValueType: string; ValueName: ""; ValueData: "{userappdata}\AUREX\{#HostName}.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Edge\NativeMessagingHosts\{#HostName}"; ValueType: string; ValueName: ""; ValueData: "{userappdata}\AUREX\{#HostName}.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\{#HostName}"; ValueType: string; ValueName: ""; ValueData: "{userappdata}\AUREX\{#HostName}.json"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Vivaldi\NativeMessagingHosts\{#HostName}"; ValueType: string; ValueName: ""; ValueData: "{userappdata}\AUREX\{#HostName}.json"; Flags: uninsdeletekey

[Code]
function JsonEscape(const Value: String): String;
var
  I: Integer;
begin
  Result := '';
  for I := 1 to Length(Value) do
  begin
    if Value[I] = '\' then Result := Result + '\\'
    else if Value[I] = '"' then Result := Result + '\"'
    else Result := Result + Value[I];
  end;
end;

function FindFrom(const Needle, Haystack: String; StartAt: Integer): Integer;
var
  Found: Integer;
begin
  if StartAt > Length(Haystack) then
    Result := 0
  else
  begin
    Found := Pos(Needle, Copy(Haystack, StartAt, Length(Haystack) - StartAt + 1));
    if Found = 0 then Result := 0 else Result := StartAt + Found - 1;
  end;
end;

function ReadAllowedOrigins(const FilePath: String): String;
var
  ManifestBytes: AnsiString;
  ManifestTextStr: String;
  StartPos, EndPos: Integer;
begin
  Result := '';
  if LoadStringFromFile(FilePath, ManifestBytes) then
  begin
    ManifestTextStr := String(ManifestBytes);
    StartPos := Pos('"allowed_origins"', ManifestTextStr);
    if StartPos > 0 then
    begin
      StartPos := FindFrom('[', ManifestTextStr, StartPos);
      if StartPos > 0 then
      begin
        EndPos := FindFrom(']', ManifestTextStr, StartPos + 1);
        if EndPos > StartPos then
          Result := Trim(Copy(ManifestTextStr, StartPos + 1, EndPos - StartPos - 1));
      end;
    end;
  end;
end;

var
  SavedAllowedOrigins: String;

procedure CurStepChanged(CurStep: TSetupStep);
var
  ManifestPath, LegacyManifestPath, HostPath, ManifestTextStr, PathValue: String;
  ManifestBytes: AnsiString;
  StartPos, EndPos: Integer;
begin
  ManifestPath := ExpandConstant('{userappdata}\AUREX\{#HostName}.json');
  LegacyManifestPath := ExpandConstant('{app}\{#HostName}.json');
  if CurStep = ssInstall then
  begin
    SavedAllowedOrigins := ReadAllowedOrigins(ManifestPath);
    if SavedAllowedOrigins = '' then
      SavedAllowedOrigins := ReadAllowedOrigins(LegacyManifestPath);
  end
  else if CurStep = ssPostInstall then
  begin
    HostPath := JsonEscape(ExpandConstant('{app}\aurex-native-host.exe'));
    if LoadStringFromFile(ManifestPath, ManifestBytes) then
    begin
      ManifestTextStr := String(ManifestBytes);
      PathValue := '"path"';
      StartPos := Pos(PathValue, ManifestTextStr);
      if StartPos > 0 then
      begin
        StartPos := FindFrom(':', ManifestTextStr, StartPos);
        if StartPos > 0 then
        begin
          StartPos := FindFrom('"', ManifestTextStr, StartPos + 1);
          if StartPos > 0 then
          begin
            EndPos := FindFrom('"', ManifestTextStr, StartPos + 1);
            if EndPos > StartPos then
              ManifestTextStr := Copy(ManifestTextStr, 1, StartPos) + HostPath + Copy(ManifestTextStr, EndPos, Length(ManifestTextStr));
          end;
        end;
      end;
      if SavedAllowedOrigins <> '' then
      begin
        StartPos := Pos('"allowed_origins"', ManifestTextStr);
        StartPos := FindFrom('[', ManifestTextStr, StartPos);
        if StartPos > 0 then
        begin
          EndPos := FindFrom(']', ManifestTextStr, StartPos + 1);
          if EndPos > StartPos then
            ManifestTextStr := Copy(ManifestTextStr, 1, StartPos) + SavedAllowedOrigins + Copy(ManifestTextStr, EndPos, Length(ManifestTextStr));
        end;
      end;
      SaveStringToFile(ManifestPath, AnsiString(ManifestTextStr), False);
    end;
  end;
end;

