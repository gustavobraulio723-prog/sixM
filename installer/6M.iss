; Instalador do 6M (Inno Setup 6). Gerado no GitHub Actions por .github/workflows/installer.yml.
; Espera a pasta "stage" (passada com /DStage=...) assim:
;   stage\launcher\  6M.exe, launcher.config.json, LeonidaClient.exe, WebView2Loader.dll, 6M-chat.exe
;   stage\jogo\      VODKA modificado (6m-port.yml) + mods\sixm_client.dll, sixm-core.bin, sixm.ini + sixm-play.exe
;   stage\servidor\  leonida-server.exe, sixm-server.exe, sixm-server.ini, server.json, resources\
; Instala na pasta do usuário (sem admin) para o launcher conseguir se auto-atualizar.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef Stage
  #define Stage "..\stage"
#endif

[Setup]
AppId={{6D0F3A52-8C1B-4E3B-9A57-6A5E5F2C6A11}
AppName=6M
AppVersion={#AppVersion}
AppPublisher=6M
DefaultDirName={localappdata}\Programs\6M
DefaultGroupName=6M
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\out
OutputBaseFilename=6M-Setup-{#AppVersion}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
UninstallDisplayIcon={app}\6M.exe
LicenseFile={#Stage}\jogo\LICENSE-VODKA.txt

[Languages]
Name: "pt"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"

[Tasks]
Name: "desktopicon"; Description: "Criar atalho na área de trabalho"; GroupDescription: "Atalhos:"

[Files]
Source: "{#Stage}\launcher\*"; DestDir: "{app}"; Excludes: "launcher.config.json"; Flags: ignoreversion recursesubdirs createallsubdirs
; launcher.config.json: não sobrescreve o do jogador (ele guarda a pasta do GTA VI)
Source: "{#Stage}\launcher\launcher.config.json"; DestDir: "{app}"; Flags: onlyifdoesntexist
Source: "{#Stage}\jogo\*"; DestDir: "{app}\jogo"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#Stage}\servidor\*"; DestDir: "{app}\servidor"; Excludes: "\server.json"; Flags: ignoreversion recursesubdirs createallsubdirs
Source: "{#Stage}\servidor\server.json"; DestDir: "{app}\servidor"; Flags: onlyifdoesntexist

[Icons]
Name: "{group}\6M"; Filename: "{app}\6M.exe"
Name: "{group}\Servidor 6M"; Filename: "{app}\servidor"
Name: "{group}\Desinstalar 6M"; Filename: "{uninstallexe}"
Name: "{autodesktop}\6M"; Filename: "{app}\6M.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\6M.exe"; Description: "Abrir o 6M"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\6M.exe.old"
Type: files; Name: "{app}\6M.exe.new.part"
