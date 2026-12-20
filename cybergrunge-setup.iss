; cybergrunge — instalador Windows (Inno Setup, v14.1.01)
; ======================================================
; Gera o Cybergrunge-Setup-v14.1.01.exe: assistente de instalação,
; pasta padrão C:\Program Files\Cybergrunge, atalhos no Menu Iniciar
; e na Área de Trabalho, e desinstalador (Painel de Controle).
;
; COMO GERAR O SETUP.EXE (no Windows):
;   1. Instale o Inno Setup 6 (https://jrsoftware.org/isdl.php).
;   2. Compile o app: cargo build --release
;      (gera target\release\cybergrunge.exe e cybergrunge-updater.exe).
;   3. Abra este arquivo no Inno Setup Compiler e clique em Build >
;      Compile (ou rode: iscc cybergrunge-setup.iss).
;   4. O instalador sai em installer\Cybergrunge-Setup-v14.1.01.exe.
;
; O instalador é PARA USAR o app (não instala o código-fonte). Para
; compilar/desenvolver, use o zip cybergrunge-v14.1.01-windows.zip, que
; traz Cargo.toml + todos os src/*.rs.
;
; Os arquivos de origem abaixo são relativos à pasta deste .iss
; (a raiz do projeto). O SetupIconFile usa o ícone oficial do app
; (assets\icon.ico) — o mesmo do .exe e da janela.

#define MyAppName "cybergrunge"
#define MyAppVersion "14.1.01"
#define MyAppVersionInfo "14.1.01.0"
#define MyAppPublisher "Victor Ícaro"
#define MyAppURL "https://github.com/victorikarocommits/cybergrunge"
#define MyAppExeName "cybergrunge.exe"

[Setup]
AppId={{8F3A2C1D-4B5E-4A7F-9C2D-1E6B8A0F3D5C}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
VersionInfoVersion={#MyAppVersionInfo}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}
DefaultDirName={autopf}\Cybergrunge
DefaultGroupName=Cybergrunge
DisableProgramGroupPage=yes
LicenseFile=README.md
; Ícone do Setup e do desinstalador (o ícone oficial do app).
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
; O instalador sai na pasta installer\ (ao lado do projeto).
OutputDir=installer
OutputBaseFilename=Cybergrunge-Setup-v14.1.01
Compression=lzma
SolidCompression=yes
WizardStyle=modern
; 64 bits (o .exe é x86_64).
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
PrivilegesRequired=admin
; Mostra a versão na tela do assistente.
VersionInfoDescription=cybergrunge v14.1.01 — editor de imagem cyber grunge

[Languages]
Name: "brazilianportuguese"; MessagesFile: "compiler:Languages\BrazilianPortuguese.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; O app e o atualizador (o atualizador tem que andar junto do .exe,
; senão o "Atualizar agora" não funciona).
Source: "target\release\cybergrunge.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "target\release\cybergrunge-updater.exe"; DestDir: "{app}"; Flags: ignoreversion
; Documentação e ícone (o ícone também fica disponível p/ trocar).
Source: "README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "assets\icon.ico"; DestDir: "{app}\assets"; Flags: ignoreversion
; NÃO instala o código-fonte: o Setup é para usar o app.

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"
Name: "{group}\{cm:UninstallProgram,{#MyAppName}}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\cybergrunge.exe.bak"
Type: files; Name: "{app}\cybergrunge-updater.exe.new"
