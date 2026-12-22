# Gerenciador de Drives

Projeto de código aberto para explorar discos do Windows, localizar programas e jogos, revisar caches, transferir arquivos com backup e acompanhar o hardware.

**Prévia 0.1.0** — A janela Tauri lista os volumes locais montados no Windows. A aba Discos mostra rótulo, montagem, capacidade e espaço livre. O filtro por volume altera o resumo. Use Atualizar depois de conectar ou remover uma unidade. A consulta respeita as cotas do usuário e mostra unidades decimais (1 GB equivale a 1 bilhão de bytes).

O painel funciona em modo de leitura. A preferência de tema fica no computador. As outras quatro abas estão em desenvolvimento. Consulte a [especificação aprovada](docs/superpowers/specs/2026-12-21-gerenciador-drives-design.md) e o [plano da v1](docs/superpowers/plans/2026-12-21-v1.md).

## Executar no Windows

Use Node.js 22.12 ou superior da linha 22, Rust estável MSVC x64, Visual Studio Build Tools com C++ x64, SDK do Windows e WebView2. Na raiz do repositório, execute em PowerShell:

```powershell
npm.cmd ci
npm.cmd run tauri dev
```

Para gerar uma prévia local com interface incorporada, execute `npm.cmd run tauri build -- --debug --no-bundle`. O arquivo fica em `src-tauri/target/debug/gerenciador-drives.exe`. Esse build de desenvolvimento pode abrir um console. Não há instalador publicado.

## Testar

```powershell
npm.cmd test
npm.cmd run build
npm.cmd exec -- playwright test
cargo fmt --manifest-path src-tauri/Cargo.toml -- --check
cargo test --manifest-path src-tauri/Cargo.toml
```

O teste visual usa Microsoft Edge e dados sintéticos. O teste nativo de enumeração requer uma unidade local acessível. Abrir a página do Vite em um navegador comum não concede acesso aos discos.

## Recursos previstos

- Inventário por volume, com ícones, localização e opções de desinstalação compatíveis com o Windows.
- Verificação rápida de temporários e caches, com revisão individual antes da limpeza.
- Transferência de arquivos pessoais com backup verificado e recuperação após interrupções.
- Monitor de CPU, GPU, RAM e discos, com temperaturas quando os sensores estiverem disponíveis.

## Distribuição prevista

O instalador para Windows será disponibilizado em formato `.exe` nas [versões do projeto](https://github.com/tajratheodoro/gerenciador-drives/releases). O código próprio usa a [licença MIT](LICENSE).
