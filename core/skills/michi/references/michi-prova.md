# michi — prova visível

No fim de fazer, se mudou código ou UI: mostrar ao {{userName}} uma prova observável, como o cliente final usaria a feature. «Os testes passam» sozinho não é prova.

## Tipo de mudança → prova

| Mudança | Prova mínima | Como |
|---|---|---|
| UI / design | ≥1 screenshot do resultado (ou demonstração na app) | skill `run` lança e captura; ficheiro em `proofs/` |
| API / backend | pedido real + resposta | comando completo + output (truncar em `proofs/<fase>.txt`) |
| CLI / script | comando real + output | idem |
| Dados / migração | contagens/consulta antes e depois | comando + output |
| Infra / config | estado observável (serviço up, comando devolve o esperado) | comando + output |
| Performance (se houver requisito) | benchmark com número vs requisito | comando + output |
| Docs / vault | ler como leitor: links resolvem, instruções reproduzem | caminho + resultado |
| Regras de agente | um cenário que a regra deve mudar | cenário + output |
| Sessão real (hooks, skills, handoff, comportamento do agente) | sessão nova a correr o cenário | herdr CLI: `herdr pane split` para abrir, `herdr pane run <pane> "..."`, `herdr pane read <pane> --lines N` para o output, `herdr pane close <pane>` no fim; output em `proofs/` |

## Regras
- Artefactos em `proofs/` ao lado do SP (`<pasta do SP>/proofs/<slug>-<n>.<png|txt>`); screenshots nunca no contexto, só o caminho (ver ficheiro só se preciso).
- Registar no SP, secção extra `## Prova` (fora das 8; `kf sp-validate` tolera): fase, comando/ação, caminho do artefacto, resultado.
- **Mostrar sempre o caminho absoluto de cada prova na resposta** (um por linha, copiável) ao apresentá-la e no relatório final; o {{userName}} não deve ter de a procurar.
- Prova fabricada é proibida: o output é o real, mesmo que falhe (reportar a falha).
- Sem prova possível: parar e perguntar ao {{userName}} (`kf perguntar`: dar outra prova / dispensar). Dispensa explícita fica registada «sem prova (dispensada pelo {{userName}})».
- Modo auto / sem interação: tentar prova alternativa; se nenhuma, registar «sem prova» e dizê-lo no relatório.
- Captura de UI: esperar por um elemento real da página (`waitFor` no `h1`/conteúdo), nunca um tempo fixo; skeleton na imagem = prova inválida, repetir.
- Baseline de testes sem as alterações (e2e/jest): usar `git worktree`, nunca `git stash` (ficheiros versionados como `test-results/.last-run.json` fazem o `pop` abortar).
- A prova de verificar (`## Prova de done`) consolida e referencia estas, não as repete.
- **SP com `gates:`/`prova:` no frontmatter:** a prova e os gates vêm do SP (`kf sp-gates <SP>`), não são inferidos; sem esses campos vale a tabela acima.
- **Pacote de provas (SPs de 2026-11-13 em diante):** o fecho gera `sp/proofs/<slug>/provas.json` e as imagens com `kf sp-provas`; `ui: sim` ou diff com ficheiro visual (`.tsx .jsx .vue .svelte .astro .css .scss .html .qml`) exige captura `depois` da app a correr (`--imagem F --tipo depois`); sem UI, um bloco ```` ```mermaid ```` na secção `## Prova` do SP que represente o desenvolvido (componentes, fluxo), não a árvore de pastas. No fecho, enviar o print ao {{userName}}. No PR vão como «Como validar», «Como reverter», diagrama e imagens (`kf pr-corpo --pacote`).
