---
name: reflect
version: 1.2.0
description: "Reflect do michi: `fase` (3 linhas, patch aplicado) ou `final` (consolidação, routing quickfix/crítico → aplicar já; resto → backlog); corre sozinho ou chamado pelo michi."
---
# reflect

`/reflect [fase|final] [<SP>]` — passo de auto-evolução do michi. Sem argumento = `final`. Sem SP funciona em sessão livre (evidência = conversa + `git diff`). Template, as 4 perguntas e o routing: `references/reflect-template.md`.

## Evidência (as sessões mudam com o handoff)
Não confiar na memória da sessão: o contexto pode ter sido limpo por `/sp-handoff` ou `[context-guard]`. Reconstruir a partir de fontes duráveis, por esta ordem:
1. `## Reflect` do SP (linhas de fase já escritas) e `## Progresso` (handoffs).
2. `## Prova`, `proofs/` junto do SP e o output dos gates do report.
3. `git log`/`git diff` da worktree do SP (`kf sb-worktree`) e o CHANGELOG.
4. Só depois a conversa atual. Se faltar evidência da fase, dizê-lo numa linha em vez de inventar.

## Custo
Em `fase` e `final`, antes de escrever: `kf sp-metricas --reflect <sp>` e mostrar custo do SP + mediana dos anteriores; se o script avisar 2x a mediana, registá-lo como fricção. Custo `-` = sem transcripts, não é zero.

## `fase`
No fim de cada fase michi, antes do handoff: `Reflect <fase>: correu mal · patch · onde` ou `Reflect <fase>: sem patch`. Aplicar o patch já (ficheiro da fase ou patch `diff`) e registar com `kf sp-reflect --sp <SP> --fase <fase> --causa "<causa>" [--patch <ficheiro.diff>]`: aplica o patch só em worktree, escreve uma só linha em `## Reflect` (sem parágrafos) e marca `recorrente 2x` se a mesma causa já existe sem patch (então corrigir na origem, com teste). Sem patch aplicável: sem `--patch`, regista «sem patch» e continua. CHANGELOG, sem commit; a linha cita o ficheiro alterado. **Acrescentar a linha ao `## Reflect` do SP** (criar a secção se faltar) para sobreviver ao handoff: `kf sp-handoff --write|--launch` recusa sem ela (`michi-orquestracao.md` §Contexto).

## `final`
Consolidação antes da proposta de commit: correr `kf docs-check --changed`; deriva de docs é gap quickfix (aplicar já). Ler as linhas de `## Reflect`, tratar só gaps transversais e «sem patch» repetidos, responder às 4 perguntas e **classificar cada gap**:

- **Crítico**: quebra de gates (testes/CI vermelho), risco de perda de trabalho ou segurança, ou gap repetido em ≥2 SPs Done.
- **Quickfix**: ≤1 ficheiro, sem testes novos, aplicável em 1 `Edit`.
- **Ambíguo** (nenhum dos anteriores, ou fronteiras duvidosas): backlog.

Corte reposto: ler `## Cortes` do plano e perguntar «algum corte foi reposto?». Se sim, registar em `## Reflect` do SP `Falha de corte: <item> · reposto em <fase/ficheiro> · SP <slug>` e tratá-lo como gap (repetido ≥2 SPs = crítico).

Routing (sem pergunta de fecho):

- **Crítico ou quickfix → aplicar já**: patch direto ao ficheiro (cita ficheiro + entrada do CHANGELOG + linha em `## Reflect` do SP), sem pergunta extra; vale em manual e auto.
- **Qualquer outro gap → apenas SP de backlog**: `kf sp-list` (projeto `improvement-backlog`, resolve pasta central e vault) antes de criar; se existe, acrescentar a ocorrência (data + SP de origem) ao `## Context` desse SP; senão `kf sp-new --project improvement-backlog --slug <gap> --priority P3` com o gap em Context/Objective (nunca no markdown antigo). Propostas de skill nova (B) também vão para backlog — skill nova nunca é quickfix; B só se o gap aparecer em ≥3 SPs Done (no vault, `sb reflect-gaps` lista-os; conta cada SP uma vez; a lista é candidata).

## Regras
- O Reflect propõe e o BMS aplica; exceções: patch direto de fase e routing quickfix/crítico (aplicar já). Nunca auto-criar skills.
- Patch **não-quickfix** (mais de 1 ficheiro, ou scripts/código, ou exige testes, ou ambíguo): destino único `improvement-backlog` (`kf sp-new --project improvement-backlog --slug <gap> --priority P3`) com o patch como Objective e a evidência do reflect em Context.
- Não esconder fricção do report. `/michi skip reflect` salta.
- Modo auto (`--auto`): corre sem `AskUserQuestion`; no `final` aplica direto só quickfix/crítico e cria SP de backlog para o resto.
- Corre ao nível de quem chama (o orquestrador), não de sub-agentes.