# Guia de release — Gerenciador de Drives 1.0.0

## Requisitos de build

- Windows 10 22H2 ou Windows 11 x64
- Node.js 22.12+
- Rust estável MSVC x64, Visual Studio Build Tools com C++ x64 e SDK do Windows
- WebView2 Runtime

## Gerar o instalador NSIS

```powershell
npm.cmd test
npm.cmd run build
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml
npm.cmd run tauri build -- --bundles nsis
```

O instalador gerado fica em:

```text
src-tauri/target/release/bundle/nsis/Gerenciador de Drives_1.0.0_x64-setup.exe
```

## Verificar hash SHA-256

```powershell
$installer = "src-tauri/target/release/bundle/nsis/Gerenciador de Drives_1.0.0_x64-setup.exe"
$hash = (Get-FileHash $installer -Algorithm SHA256).Hash
(Get-FileHash $installer -Algorithm SHA256).Hash.Length -eq 64
$hash
```

Publique o arquivo `.exe` acompanhado do valor `SHA256` nas [versões do projeto](https://github.com/tajratheodoro/gerenciador-drives/releases).

## Licenças, WebView2 e assinatura

- Código próprio licenciado sob **MIT** ([LICENSE](../LICENSE)). Consulte dependências em [THIRD-PARTY-NOTICES.txt](../THIRD-PARTY-NOTICES.txt).
- O modo NSIS está configurado para `currentUser` em `PortugueseBR`. O Windows precisa do **Microsoft Edge WebView2 Runtime** (instalado nativamente no Windows 11 e atualizado no Windows 10 22H2).
- **Assinatura digital:** se não houver certificado de assinatura de código configurado, o instalador é distribuído **sem assinatura digital**. Informe isso explicitamente nas notas da versão.

## Checklist de validação antes da publicação

- [ ] Instalar, abrir, executar e desinstalar em **Windows 10 22H2 x64** limpo.
- [ ] Instalar, abrir, executar e desinstalar em **Windows 11 x64** limpo.
- [ ] Validar contraste, foco por teclado, movimento reduzido e escala nativa de 100% a 200%.
- [ ] Testar fluxo prático de desinstalação em VM descartável.
- [ ] Conferir métricas de CPU/RAM do Monitor com o Gerenciador de Tarefas do Windows.
- [ ] Verificar o hash SHA-256 do instalador final antes de publicar no GitHub Releases.

## Limitações conhecidas da 1.0.0

- GPU, temperaturas (°C) e taxas de leitura/escrita por disco físico aparecem como **Indisponível** quando não há provedor de sensor nativo compatível (nenhum driver de terceiros é instalado automaticamente).
- A desinstalação de aplicativos de Registro e pacotes AppX não protegidos encaminha às **Configurações do Windows** (`ms-settings:appsfeatures`) para manter a remoção segura e oficial; jogos Steam usam `steam://uninstall/<appid>`.
- A transferência própria cobre apenas arquivos e pastas pessoais locais (sem UNC, EFS, ADS, links, placeholders ou pastas gerenciadas pelo Windows/Steam).
- Resíduos incertos encontrados na verificação rápida nunca são selecionados automaticamente e exigem inspeção manual.
