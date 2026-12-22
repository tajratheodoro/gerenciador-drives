# Gerenciador de Drives — desenho da versão 1

**Estado** — Em revisão. A escolha de Tauri, React e Rust está confirmada. As decisões de escopo, distribuição e segurança abaixo são propostas para aprovação.

## Objetivo

Permitir que uma pessoa descubra o que ocupa cada disco do computador, recupere espaço e transfira arquivos com uma cópia recuperável. O programa deve explicar o que encontrou, o que pode alterar e como conferir o resultado. Interface em português do Brasil, operação local, sem conta ou envio do inventário.

## Abordagens

O responsável pelo projeto escolheu Tauri com React e Rust pela liberdade de composição da interface e pelo controle das operações locais. Electron com React facilitaria compartilhar código JavaScript, com o custo de distribuir o navegador. C# com WinUI 3 ofereceria controles nativos, com trabalho adicional para adaptar as referências em React.

Proponho Tauri 2, React com TypeScript e Rust estável. Alvo inicial de distribuição em Windows 10 22H2 e Windows 11 x64. Validar ambos antes de anunciar compatibilidade. Licença MIT proposta para código próprio, sujeita à aprovação. Conferir licenças de bibliotecas, ícones e fontes antes da inclusão. Usar as referências como inspiração visual.

## Experiência

Abrir em Discos. Exibir cada volume com rótulo, letra ou ponto de montagem, capacidade, espaço usado e disponível. Selecionar um volume filtra os resultados. Manter o filtro visível ao alternar de aba, com opção Todos. Distinguir o volume lógico do dispositivo físico.

| Aba | Ação principal | Resultado esperado |
| --- | --- | --- |
| Discos | Analisar um volume | Explorar pastas por tamanho, localizar arquivos grandes e abrir no Explorador |
| Aplicativos | Buscar ou filtrar por disco e tipo | Ver ícone, nome, origem, versão, tamanho, localização e opções de desinstalação |
| Limpeza | Fazer verificação rápida | Conferir itens, selecionar arquivos, revisar total e enviar à Lixeira |
| Transferências | Selecionar arquivos ou pastas e destino | Acompanhar backup, cópia, verificação e conclusão. Consultar histórico e restaurar |
| Monitor | Selecionar dispositivo | Consultar uso, temperatura e histórico recente de CPU, RAM, GPU e discos |

Cada tela diferencia carregamento, resultado vazio, acesso parcial e falha. Trabalho demorado permite cancelar nos pontos seguros. Trocar de aba mantém o progresso visível. Ao perder um volume, suspender a operação e exigir nova validação antes de continuar.

### Direção visual

Painel escuro inicial, tema claro opcional e preferência persistida. Barra em cápsula com ícone e rótulo da aba ativa. Disponibilizar nome acessível e dica em todas as abas. Cartões de métricas com matriz de pontos, valores numéricos legíveis e unidades. Estrelas discretas no fundo, fora dos gráficos. Usar os tons amostrados da referência.

| Uso | Cores |
| --- | --- |
| Fundo e superfícies escuras | `#04202E`, `#0A3C55` |
| Superfícies e seleção | `#0F5D83`, `#1685B3` |
| Destaques e superfícies claras | `#4FB2DB`, `#98D4EE`, `#E1F2FA` |

Validar contraste mínimo de 4,5 para 1 em texto normal, foco visível, teclado e escala de tela de 100% a 200%. Sinalizar risco com texto e ícone.

| Local proposto | Frequência e objetivo | Movimento proposto |
| --- | --- | --- |
| Botão de ação | Frequente, confirmar pressão | Escala de 1 a 0,98 em 100 ms, ease-out |
| Confirmação de limpeza | Ocasional, mostrar mudança de estado | Revelar resumo e botões com opacidade de 0 a 1 e escala de 0,98 a 1 em 180 ms, ease-out |
| Etapa concluída | Ocasional, distinguir conclusão de espera | Trocar anel por marca de conclusão com opacidade de 0 a 1 em 160 ms, ease-out, após evento real |
| Seletor de tema | Rara, orientar troca entre sol e lua | Girar indicador 90 graus em 220 ms, ease-in-out |

Com movimento reduzido, usar só opacidade em 80 ms. Atalhos e foco respondem imediatamente. Evitar animação de números e traçado de gráficos para preservar a leitura. Fundo estático para reduzir distração e consumo no monitor. Priorizar o indicador de etapas, que distingue cópia de verificação.

Referências de interação incluem [Daylight Dial](https://21st.dev/%40louisstudios/components/daylight-dial), [Animate UI](https://animate-ui.com/docs/primitives) e os vídeos de ícones e widgets fornecidos.

## Regras de funcionamento

### Inventário

Ler volumes locais montados e consultar espaço livre sem varrer arquivos na abertura. Iniciar varredura detalhada sob demanda, em segundo plano. Evitar ciclos, junções, links e contagem duplicada de arquivos com múltiplos vínculos. Indicar áreas inacessíveis e separar tamanho lógico de espaço alocado. Não atribuir espaço não identificado a lixo.

Consultar registros de desinstalação por usuário e máquina, nas duas arquiteturas, pacotes do usuário atual e manifestos locais do Steam. Associar instalações por evidência de caminho e identidade. Mostrar todas as localizações conhecidas e um grupo de localização desconhecida. Distinguir tamanho informado, medido e indisponível. Extrair ícones locais sem executar programas. Usar ícone genérico quando necessário. Programas portáteis podem aparecer apenas no explorador de arquivos.

### Limpeza

A verificação rápida consulta regras locais versionadas para temporários do usuário e caches conhecidos de navegadores e aplicativos. Começar por arquivos temporários com mais de sete dias e caches de disco do Edge e Chrome fechados. Excluir do escopo cookies, perfis completos, senhas, sessões, saves, Downloads, documentos, arquivos em uso e itens de sistema. Não seguir links ou atravessar pontos de montagem.

Procurar possíveis resíduos em pastas específicas de aplicativos com base no inventário anterior e em regras por produto. Mostrar evidência e incerteza. Ausência de registro sozinha não autoriza remoção. Resíduos incertos ficam disponíveis para inspeção manual. Nunca selecionar automaticamente.

Antes de limpar, mostrar caminho, motivo, idade e espaço estimado. Exigir seleção e confirmação explícitas. Revalidar identidade, caminho e estado do arquivo imediatamente antes da ação. Se a Lixeira estiver indisponível, pular o item. Informar falhas e variação real de espaço livre separadamente do total enviado à Lixeira. Esvaziar a Lixeira fica a cargo do usuário.

### Desinstalação

Mostrar apps tradicionais, jogos e apps pré-instalados. Pedir confirmação com nome e origem. Acionar o fluxo oficial do Windows, do instalador registrado validado ou do launcher. Encaminhar à tela de aplicativos instalados quando a ação direta for insegura. Não interpretar comandos arbitrários por shell. Manter componentes protegidos bloqueados e explicar o motivo. Atualizar o inventário depois da saída do desinstalador e distinguir solicitação iniciada de remoção confirmada.

Referência da [Microsoft sobre desinstalação](https://support.microsoft.com/en-us/windows/apps/uninstall-or-remove-apps-and-programs-in-windows).

### Transferências e recuperação

O fluxo próprio cobre arquivos e pastas pessoais comuns entre volumes locais NTFS. Não mover manualmente diretórios gerenciados por instaladores, pelo Windows ou por launchers. Para jogos e apps, orientar pelo procedimento suportado pelo fornecedor, por exemplo [armazenamento do Steam](https://help.steampowered.com/pt-br/faqs/view/4BD4-4528-6B2E-8327). Indicar que saves podem estar em outro local e que o backup próprio não cobre operações externas.

1. Validar identidade dos volumes, espaço para backup e destino, permissões, conflitos e caminhos sobrepostos. Bloquear links, arquivos de nuvem não locais, arquivos criptografados, fluxos alternativos e outros casos em que a cópia não preserve os dados. Não sobrescrever arquivos.
2. Criar manifesto persistente com identificadores, caminhos, tamanhos, datas e hashes SHA-256. Copiar para pasta de backup escolhida fora da origem e do destino final. Recomendar outro dispositivo físico e avisar quando houver risco compartilhado. Verificar todo o backup antes de iniciar a transferência.
3. Copiar para área temporária no volume de destino, validar os hashes por releitura e publicar sem substituir itens existentes. Verificar o conjunto completo. Preservar datas e atributos compatíveis. Explicar a herança de permissões do destino antes de confirmar.
4. Solicitar confirmação separada para enviar os originais à Lixeira. Verificar novamente se origem e destino permanecem íntegros. Enviar somente arquivos correspondentes ao manifesto, nunca apagar uma árvore inteira. Se a Lixeira não aceitar algum arquivo, manter o original e indicar cópia parcial ou pendente de retirada. Nunca recorrer à exclusão permanente. Manter o backup até exclusão manual. Se houver divergência, preservar os originais restantes e informar a etapa exata.
5. Após falha, cancelamento ou reinício, reconstruir o estado pelo diário por arquivo e conferir arquivos existentes. Na v1, oferecer restauração em pasta vazia a partir do backup verificado ou início de nova operação. Não retomar ações de remoção automaticamente. Testar interrupção durante a retirada dos originais. Jamais prometer risco zero.

### Monitoramento

Coletar em segundo plano enquanto a aba estiver aberta. Amostrar a cada dois segundos e manter cinco minutos em memória. Mostrar uso da CPU e GPU, RAM ocupada e total, atividade e taxas de leitura e escrita por disco físico. Exibir temperaturas em °C somente quando houver leitura atribuível ao dispositivo. Usar contadores do Windows e provedores de sensores compatíveis, sem instalar drivers automaticamente. Identificar falta de sensor, permissão ou leitura recente. Não substituir ausência por zero.

## Arquitetura e privacidade

React apresenta dados e envia intenções. Rust enumera recursos, controla tarefas, valida caminhos e executa operações. Restringir comandos Tauri às funções necessárias. A interface referencia itens por identificadores emitidos pelo backend. Revalidar ações no backend, inclusive após alteração de arquivos ou troca de unidade. Sem terminal genérico ou conteúdo remoto na janela principal.

Executar como usuário comum. Deixar elevação a cargo dos fluxos oficiais quando necessária. Permitir uma operação de alteração por vez. Persistir preferências, inventário mínimo anterior e diário de transferências em armazenamento local por usuário. Não registrar conteúdo de arquivos. Não incluir históricos, caminhos pessoais, artefatos ou credenciais no Git. A escolha das bibliotecas, estrutura interna e formato do diário cabe à implementação, desde que a recuperação após interrupção seja demonstrada.

## Marcos e critérios de saída

| Marco | Evidência para encerrar |
| --- | --- |
| 1. Fundação | Licença definida, README, .gitignore, processo da v1, janela Tauri, navegação e temas verificados |
| 2. Inventário | Volumes reais, análise cancelável, ícones, filtros, caminhos desconhecidos e permissões testados |
| 3. Limpeza e desinstalação | Prévia e proteção contra troca de caminho testadas. Fluxos de remoção validados em máquina descartável |
| 4. Transferências | Backup e restauração conferidos byte a byte. Testes de disco cheio, desconexão, conflito, alteração simultânea e interrupção em cada etapa |
| 5. Monitor e publicação | Métricas comparadas com ferramentas do Windows, sensores ausentes testados, instalador e desinstalação validados em ambiente limpo |

O coordenador lê o processo da v1, README, estado do Git e últimos commits antes de distribuir tarefas independentes. Registra responsáveis, trabalho concluído, etapa atual, bloqueios, testes e próxima ação no documento de processo. Integra e verifica cada marco, atualiza o README, faz commits curtos sem atribuição automática e envia ao GitHub. Nenhum teste destrutivo usa dados pessoais.

Distribuir instalador NSIS em `.exe` pelo GitHub Releases com versão, hash SHA-256, instruções sobre WebView2, notas de versão e limitações conhecidas. Proponho assinatura digital opcional na primeira versão. Se não houver certificado, informar claramente que o instalador não foi assinado. A v1 exige testes automatizados do backend e da interface, validação manual nos sistemas suportados e recuperação demonstrada. Não publicar enquanto houver risco conhecido de perda de dados nos fluxos aceitos.
