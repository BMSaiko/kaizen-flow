---
name: pr-fase
description: Abre o PR com a template padrão (feito, decisões, por fazer, prova) a partir do SP, do relatório `kf auditar` e do review. Usar na fase ship do michi.
version: 1.1.1
---
# pr-fase

Só depois do ciclo `/auditar` APROVADO (exceção: §Sem review). Push e done: `michi/references/michi-gates.md` §Done.

`kf pr-corpo <SP.md> --review <estado.json> [--auditoria <relatorio kf auditar>] [--repo R] [--titulo T] [--base B] [--pacote <sp/proofs/slug>] [--url-base U] [--criar] [--dry-run]`

Sem `--criar` (ou com `--dry-run`, que nunca cria) imprime o corpo (template `PR_TEMPLATE.md`: O que foi feito, Decisões tomadas, O que ficou por fazer, Prova). O corpo vem do SP (Objective, Progresso, Decisões, Por fazer, Prova de done) mais o relatório `kf auditar` e o veredicto do review.

| `pr:` do SP | Com `--criar` |
|---|---|
| auto | `gh pr create` (rc 0) |
| pergunta | rc 3: pedir confirmação ao {{userName}} com `kf perguntar` |
| nunca / em falta | rc 4, não cria |

`--repo` é o caminho local do repo (cwd do `gh`), não `owner/nome`; o SP precisa de `pr:` no frontmatter.

Antes de `gh pr create`, corre `kf privacy-audit .`; hits = rc 1, PR não criado.

Outros rc: 2 review não aprovado; 5 corpo sem «feito» ou sem «prova»; 6 base ambígua.

A «Prova» inclui os paths `proofs/...` citados no SP, os comandos das `gates:` e o veredicto do review. Base: `--base` manda; senão a única entre `origin/main|master|dev`; mais de uma = rc 6, perguntar ao {{userName}}. O corpo é limpo de linhas `Co-Authored-By`/`Generated with` (regra em `michi/references/michi-modo-auto.md` §Proibições).

## Sem review

Não há revisor independente: usar `kf pr-corpo <SP.md> --sem-review`, que escreve «Review real: não feito» na Prova. `--review <estado.json>` só com um veredicto APROVADO de `kf auditar ciclo`; um veredicto não aprovado dá rc 2, mesmo com `--sem-review`.

## Provas visuais

Com `--pacote` o corpo acrescenta «Como validar», «Como reverter» e as imagens de `provas.json` (gerado por `kf sp-provas`, ver skill `report`). Repo privado: commitar as imagens no ramo e usar `--url-base https://github.com/<owner>/<repo>/blob/<sha>/<pasta>` (sha, não ramo): o link `?raw=true` renderiza para quem tem acesso ao repo.

## Vigia do PR

Depois de `gh pr create` (rc 0), correr sem perguntar, em background, `kf ci-watch <nº> --repo <owner/repo>`. rc 5 = falha real (resumir o log com `kf log-resumo --file <log>`); rc 7 = infra presa. Avisar o {{userName}} ao parar; nunca fazer merge nem push daqui. Projeto com `desenvolvimento.metodo: worktree-pr` fecha com `kf pr-fechar <nº|URL> --repo <caminho-local>` (merge só com checks verdes; regra em `michi-modo-auto.md` §Autorizações).
