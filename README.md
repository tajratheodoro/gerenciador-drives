# Gerenciador de Drives

Projeto de código aberto para explorar discos do Windows, localizar programas e jogos, revisar caches, transferir arquivos com backup e acompanhar o hardware.

**Versão 1.0.0 (pré-publicação)** — Todas as cinco abas estão implementadas e validadas por testes automatizados: **Discos**, **Aplicativos**, **Limpeza**, **Transferências** e **Monitor**. A consulta respeita as cotas do usuário e mostra unidades decimais (1 GB equivale a 1 bilhão de bytes).

A preferência de tema fica no computador. Consulte a [especificação aprovada](docs/superpowers/specs/2026-12-21-gerenciador-drives-design.md), o [plano da v1](docs/superpowers/plans/2026-12-21-v1.md) e o [guia de release](docs/release.md).

## Analisar um volume

1. Em **Discos**, clique em **Analisar** no volume desejado. A leitura começa sob demanda. Você pode trocar de aba, acompanhar o número de itens processados e cancelar a operação.
2. Confira o tempo decorrido e o tempo restante estimado. A previsão usa o espaço ocupado no início da análise e o ritmo médio de contabilização dos arquivos. Ela varia com o tamanho dos arquivos e com as permissões. Enquanto não houver uma amostra útil, o painel mostra **Calculando…**.
3. Em **Por pasta**, clique no nome de uma pasta para explorar seu conteúdo. Use o caminho acima da lista para voltar. Os resultados vêm em páginas de 50 itens, em ordem decrescente de espaço alocado. As barras comparam cada item com o maior da página.
4. Em **Maiores arquivos**, consulte até 50 arquivos de todo o volume. O ícone de pasta à direita seleciona o item no Explorador sem executá-lo. Se a identidade mudar, refaça a análise.
5. Use **Fechar** para descartar o relatório da memória antes de analisar outro volume.

O tamanho lógico soma os bytes dos arquivos. O espaço alocado reflete a alocação informada pelo sistema de arquivos. A análise ignora junções, pontos de redirecionamento e itens indisponíveis localmente. Arquivos com vários vínculos físicos contam uma vez, na primeira pasta encontrada. O aviso de acesso parcial indica itens ignorados ou inacessíveis. Os totais podem diferir do uso do volume por permissões, dados do sistema ou alterações durante a leitura.

A análise guarda metadados na memória enquanto o relatório está aberto. Volumes com muitos arquivos podem exigir bastante RAM. Nenhum inventário é enviado a servidores.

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

O teste visual usa Microsoft Edge e dados sintéticos. Os testes nativos requerem uma unidade local acessível e uma pasta temporária que aceite vínculos físicos e junções. Para testar a seleção do plano da v1 no Explorador, use `cargo test --manifest-path src-tauri/Cargo.toml scan_reveal_plan -- --ignored`. Abrir a página do Vite em um navegador comum não concede acesso aos discos.

## Consultar aplicativos

1. Em **Aplicativos**, aguarde a leitura de Registro (HKCU/HKLM, 32 e 64 bits), Steam e pacotes AppX do usuário atual. Nenhum caminho pessoal ou inventário é enviado a servidores; duas gerações mínimas (`id` e `name`, sem caminhos ou ícones) ficam salvas localmente.
2. Combine a busca por nome (ignora acentos e caixa), o filtro por **Volume** (compartilhado com **Discos**, incluindo **Volume desconhecido**) e o filtro por **Tipo** (Aplicativos ou Jogos).
3. Para instalações com pasta única em volume identificado e sem tamanho informado, use **Medir pasta**. Apenas uma medição roda por vez e ela pode ser cancelada mesmo após filtrar a lista. O backend valida os ancestrais contra troca de pasta e ignora junções, pontos de redirecionamento e itens indisponíveis localmente.

## Recursos implementados

- **Discos:** volumes montados, análise cancelável por pasta, maiores arquivos e seleção segura no Explorador.
- **Aplicativos:** inventário por volume (Registro 32/64 bits, Steam e AppX), medição de pasta única e abertura do fluxo oficial de desinstalação (Steam ou Configurações do Windows) com bloqueio de pacotes protegidos.
- **Limpeza:** verificação rápida de temporários (> 7 dias) e cache de disco de Edge e Chrome fechados, separação de resíduos incertos e envio confirmado apenas para a Lixeira.
- **Transferências:** backup verificado com SHA-256, cópia verificada sem sobrescrita, retirada opcional dos originais à Lixeira e restauração em pasta vazia a partir do diário persistido.
- **Monitor:** leitura de CPU e RAM a cada 2 segundos enquanto a aba está aberta (janela de 5 minutos / 150 amostras), sinalizando sensores indisponíveis e leituras desatualizadas sem substituir ausência por zero.

## Distribuição

O instalador NSIS para Windows x64 pode ser gerado com `npm.cmd run tauri build -- --bundles nsis`. Consulte o [guia de release](docs/release.md) para verificação de SHA-256, notas sobre WebView2, assinatura digital e limitações conhecidas. O código próprio usa a [licença MIT](LICENSE).
