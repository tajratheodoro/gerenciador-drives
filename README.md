# Gerenciador de Drives

Projeto de código aberto para explorar discos do Windows, localizar programas e jogos, revisar caches, transferir arquivos com backup e acompanhar o hardware.

**Fase atual** — [Especificação aprovada](docs/superpowers/specs/2026-12-21-gerenciador-drives-design.md). O [plano da v1](docs/superpowers/plans/2026-12-21-v1.md) acompanha as entregas, testes e pendências. A primeira etapa é a janela em Tauri 2, React, TypeScript e Rust. Ainda não há instalador disponível.

## Recursos previstos

- Inventário por volume, com ícones, localização e opções de desinstalação compatíveis com o Windows.
- Verificação rápida de temporários e caches, com revisão individual antes da limpeza.
- Transferência de arquivos pessoais com backup verificado e recuperação após interrupções.
- Monitor de CPU, GPU, RAM e discos, com temperaturas quando os sensores estiverem disponíveis.

## Distribuição prevista

O instalador para Windows será disponibilizado em formato `.exe` nas [versões do projeto](https://github.com/tajratheodoro/gerenciador-drives/releases). O código próprio usa a [licença MIT](LICENSE).
