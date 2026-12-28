---
name: kf-ship
description: "Leva o ramo ao merge: PR, ciclo `/auditar`, testes do {{userName}} intactos, CI vigiado e merge só com verde. Usar com «/kf-ship» quando o código está pronto."
version: 1.1.0
---
# kf-ship

Chamado pela fase ship do michi. Os testes são o contrato: o {{userName}} escreve os testes, o agente faz o código passar. Orquestra skills e scripts existentes; não reimplementa nenhum.

## Pré-condições

- Ramo de trabalho (nunca o `ramo_principal`, `main` ou `master`): no principal, parar e dizer porquê.
- Método do projeto em `kaizen.config.json` → `desenvolvimento`. Só `worktree-pr` permite merge autónomo (`pr_merge: auto-se-verde`); `direto`, `worktree-merge` ou sem método = abrir o PR e reportar `bloqueado: método não permite merge`.
- Árvore limpa (commits feitos pelo fluxo normal, sem atribuição a agentes).

## Fluxo

Retomável: antes de começar, ler o estado real (`git status`, commits por enviar, `gh pr view`, CI, `## Report` do SP) e entrar no primeiro passo por fazer; o que já está feito não se repete. Com o PR já merged, seguir para as ações de rc 0 e a §Limpeza.

1. **Contrato**: `kf ship-testes-guard <base>..HEAD --repo <repo>` (base = `origin/<ramo_principal>`). rc 1 = teste apagado ou com menos asserts: repor os testes e corrigir o código, nunca o contrário; rc 3 = sem testes: parar e pedir testes ao {{userName}}.
2. **Gates locais**: done único em `michi/references/michi-gates.md` §Done. Repo com CI: correr também o conjunto do CI (`kf quality --base origin/<ramo_principal>`) e, se o diff depende do ambiente (binário `kf`, `PATH`), os testes numa cópia limpa; evita rondas de CI vermelho.
3. **Review**: `/auditar` e o ciclo (`kf auditar ciclo`) até APROVADO (ESCALAR = parar e perguntar). Cada correção volta ao passo 1.
4. **PR**: se o ramo já tem PR (`gh pr view --json number`), reutilizar; senão `kf pr-corpo <SP.md> --review <estado.json> --repo <caminho-local> --criar`, só com `/auditar` APROVADO (sem revisor independente: `--sem-review` em vez de `--review`); respeita `pr:` (rc 3 = pedir confirmação com `kf perguntar`; rc 4 = não cria). Base = `ramo_principal` do método. Imagens em repo privado: commitar no ramo e passar `--url-base https://github.com/<owner>/<repo>/blob/<sha>/<pasta>`.
5. **Vigia e merge**: primeiro `kf ci-watch <nº> --repo <owner/repo>` (cancela e relança uma vez jobs presos, repete flakes de `flakes.toml`; rc 5 = falha real com job e log (resumir com `kf log-resumo --file <log>`, nunca colar o log inteiro), rc 7 = infra presa; sem `ScheduleWakeup` nem `gh` à mão), depois `kf pr-fechar <nº> --repo <caminho-local>` (vigia com `kf pr-watch` e faz merge só com checks verdes e permissão do método; nunca `--admin`, nunca force). `--repo` tem semânticas diferentes: `ci-watch` quer `owner/repo`; `pr-fechar` lê o `kaizen.config.json` do caminho dado, logo tem de ser o checkout local (correr do cwd do repo com `--repo .`); com `owner/repo` sai rc 64 «projeto sem método worktree-pr».
6. **Report** numa linha por desfecho; o URL do PR vai para `## Report` do SP (`kf sp-fechar` só fecha com esse PR merged; `kf ship-proof` audita os Done):

| rc `pr-fechar` | Desfecho | Próximo passo |
|---|---|---|
| 0 | merged | repo kaizen-flow: fazer a §Limpeza e fechar o SP (`kf sp-fechar`, que atualiza o checkout principal e instala o `kf`); conferir a linha `self-update:` |
| 10 | pronto, sem permissão de merge | pedir merge ao {{userName}} |
| 11 | bloqueado (checks vermelhos, review pedida, fechado, caminhos de risco) | corrigir e repetir do passo 1; caminhos de risco (`riskPaths`): não há nada a corrigir, perguntar ao {{userName}} como a mensagem do comando indica (com `#<nº>` e o commit; só com «Sim», `gh pr merge <nº>`) |
| 12 | conflito | rebase sobre a base e repetir do passo 1 |
| 3, 4 | vigia parou | relançar o passo 5 |

Merge negado pelo harness (classificador do modo auto ou permissão recusada), mesmo com `merge: auto` e rc 0 esperado: tratar como rc 10, pedir o «sim» do {{userName}} e só então repetir o passo 5; nunca contornar a negação.

## Limpeza (só depois do merge)

1. `kf sb-worktree clean <slug> --repo <caminho-local>` remove a worktree e o ramo deste PR; recusa (suja ou por integrar) = reportar, nunca forçar.
2. `kf wt-curator --repo <caminho-local>` (só leitura) e procurar `COMMIT_*.md` por executar. Não remover nada disto: listar no report e perguntar ao {{userName}}.

Report final: cada passo como feito, pendente ou bloqueado, com a prova (rc, URL, SHA).

## Proibições

- Nunca alterar branch protection, nunca `--admin`, nunca force push.
- Nunca editar testes existentes para remover asserts ou apagar testes (a guarda falha).
- Nunca `Co-Authored-By` nem «Generated with» em commits ou PRs.

Testes: `cargo test -p kf-quality ship_tests_guard` e `cargo test -p kf-pr run_characterization`.
