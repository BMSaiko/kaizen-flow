# michi — fase Gates (5)

Ordem fixa: **gates → auditar → review**. Cada passo só corre se o anterior estiver verde; `skip auditar|review` salta só esse passo, nunca os gates.

## Gates por tipo de repo

`kf sp-gates --sugerir <repo>` imprime o bloco `gates:` para colar no frontmatter do SP (Python: `ruff`, `mypy`; TS: `tsc --noEmit --strict`; ratchet de dívida: `kf quality-ratchet`).

| Tipo (deteção) | Comandos |
|---|---|
| Node (`package.json`) | `npm run lint`, `npm run typecheck`, `npm run build`, `npm test` (só os scripts que existem) |
| Tauri (`src-tauri/Cargo.toml`) | `cargo check --manifest-path src-tauri/Cargo.toml` + os de Node |
| Python (`pyproject.toml`/`pytest.ini`/`setup.cfg`) | `python -m pytest -q` |
| Vault (`sb test-fast`) | `kf context-budget`, `sb test-fast` |

## Perfil `qualidade`

Se `kaizen.config.json` tem `qualidade: {bloqueantes, consultivos, fases}`, correr `kf sp-gates <SP> --repo <repo-alvo>`: junta os gates do perfil aos do SP (sem duplicar); `bloqueantes` travam como os do SP, `consultivos` correm no fim e só registam (`consultivo aviso` na tabela). `--perfil <repo>` sugere o bloco. O SP não desliga o perfil. No fecho, `kf pr-fechar <PR> --sp <slug> --auditoria-relatorio F --review-estado F` volta a correr os bloqueantes e exige auditar «sem achados» e review `APROVADO`; falha = rc 11, sem merge, SP `bloqueado` com o motivo. Detalhe: `docs/config.md`.

## Execução e resumo

- `kf sp-gates <SP> [--full]`: por ordem, pára no primeiro vermelho (rc 1) e nunca corre os seguintes.
- Saída: por gate `comando`, `rc`, tempo e últimas 10 linhas; no fim tabela `# | comando | RC | estado` (`verde`, `VERMELHO`, `TIMEOUT`, `cache`, `não correu`). Cola-se no Report.
- Sem `|| true`, sem `--force`, sem segredos: o script recusa (rc 2) antes de correr.
- **Retry:** falha = corrigir a causa e repetir todos com `--full`; o limite vem de `max_tentativas` do perfil (`michi-perfis.md`).

## Orçamento de gates (quando correr)

- **Cache:** `kf sp-gates` salta um gate verde cuja árvore git (HEAD, diff e ficheiros novos) e comando não mudaram; `inputs:` restringe o hash a ficheiros, `cache: false` desliga-o. `kf ci-watch`, `gh …` e `git fetch` nunca usam cache. `--full` ignora a cache.
- **Durante a DA:** só o teste do passo (`cargo test -p <crate> <filtro>`, `sb test-fast`); nunca a suite completa por passo.
- **Fase 5:** `kf sp-gates <SP>` uma vez com a árvore final; sem alterações desde o último verde = cache, não repetir à mão.
- **Suite completa:** uma só vez, pré-merge (`/kf-ship`, `kf sp-fechar`); o CI cobre o mesmo hash, não se repete localmente depois do push.
- **Após fix de um vermelho:** correr só o gate que falhou e depois `--full` uma vez, nunca a suite completa a cada tentativa.
- **Medir:** `kf bottlenecks` mostra «gates by time» (corridas, tempo, repetidas); abrir SP se um tipo de gate passar 10% do tempo de ferramentas.

## Fase de testes (`test.cmd` da config)

`kf sp-gates --testes <repo-alvo> --sp <SP> [--timeout N]` corre o `test.cmd` de `<repo-alvo>/kaizen.config.json` (gravado por `kaizen init`, editável) como gate, em `<repo-alvo>`, e regista cada tentativa na secção `## Testes` do SP (`- tentativa N: comando rc=… estado`), que o Report lê.

| RC | Significado | Ação |
|---|---|---|
| 0 | verde | seguir para auditar |
| 1 | vermelho ou `TIMEOUT` | bloqueia o avanço; corrigir a causa e repetir |
| 2 | `test.cmd` proibido (`--force`, `git reset --hard`, segredos, …) | nada corre; corrigir a config |
| 3 | sem `test.cmd` | nada corre, fica um aviso no SP; **perguntar ao {{userName}}** (`AskUserQuestion`) o comando, nunca saltar em silêncio |
| 4 | limite atingido | `max_tentativas` falhas seguidas e `gate-falha` em `parar_se` (mesma regra do DA): parar e escalar |

- Só corre comandos vindos da config do projeto, nunca de argumentos nem do corpo do SP.
- As falhas seguidas contam-se desde o último verde; um verde zera o contador.

## Passos seguintes

`/auditar` (só leitura; achados viram SPs com `--criar-sps`) → ciclo `/auditar` fase 7 (`kf auditar ciclo`; painel `revisor` independente via `kf sp-revisor`, `--inline` só se simples/sem painéis; 3 iterações, depois escalada). Detalhe: `michi-fases-detalhe.md` §Fase 5.

## Gates de design (`ui: sim`)

Com `ui: sim` no frontmatter, `kf sp-gates <SP> --repo <repo-alvo>` junta `ds-lint` (bloqueante) e `ds-verify` (bloqueante com Playwright no repo, senão consultivo com aviso, rc 3 nunca verde). Baselines só com `--atualizar-baselines`, registado no SP. Detalhe: `design-system/references/verificacao.md`, `docs/config.md`.

## Fase 5: gates e prova de done (detalhe)

**Definição de done única (dono desta regra).** Um SP só está done com tudo abaixo verde, verificável por comando:
- **Gate completo local:** suite completa — testes, lint, cobertura e ratchet — verde uma vez antes de `git push` (ver «Orçamento de gates»); não basta o que o diff tocou.
- **Base integrada:** merge/rebase da base (`master`/`main`) no ramo antes do push; worktree atrás da base = merge primeiro.
- **Pré-check de migration:** backup feito e `supabase projects list` (projeto ligado confirmado) antes de qualquer migration; ordem fixa na memória `backup-antes-de-migrations`.
- **Checklist deliverable→evidência:** tabela no report (`report/references/report-template.md`); dry-run ou evidência ausente = `PENDING`; qualquer `PENDING` impede `kf sp-move ... done`.
- **Release só Done** com release notes presentes na checklist.

5. **Gates.** Correr os comandos de verificação do projeto (build, testes, lint, typecheck, e2e); cada comando e o seu RC vão para o Report. Gate falhado: corrigir a causa e repetir todos, sem `|| true`.
   **Vault/scripts:** `sb test-fast` (só o que o diff tocou) em cada fase; `sb test-fast full` (suite completa) no fecho.
   **Gate `auditar`** (após DA, antes do Report): `/auditar rapido|normal` sobre o diff da DA; achados viram SPs (`--criar-sps`) executados com prova; só passa sem confirmados abertos ou com decisão do {{userName}}. `skip auditar` salta-o (modo auto: corre sempre, sem perguntar).
   **Gate `review`** (após `auditar`, antes do PR): revisor independente (`kf sp-revisor`) e ciclo corrigir → reauditar (`kf auditar ciclo`); APROVADO segue para PR, ESCALAR (3 iterações) pede decisão ao {{userName}}. `skip review` salta-o.
   **Fase `ship`** (após ciclo `/auditar` APROVADO): `/kf-ship` leva o ramo ao merge (contrato de testes, PR via `/pr-fase` respeitando `pr:`, vigia CI, merge só com verde, método e `merge:` a permitir; rc 10 = pedir merge ao {{userName}}); sem atribuição a agentes. `pr: nunca` = parar antes do PR. O ship nativo do harness só o {{userName}} o escreve.
   **Prova de done (antes de `kf sp-move ... done` e do `COMMIT_*.md`).** Agir como o cliente final da feature: executar o caminho real do
   utilizador (app/CLI/comando, skill `run` se aplicável; em docs/vault,
   ler o resultado como leitor: links resolvem, instruções reproduzem; em
   regras de agente, um cenário que a regra deve mudar). Julgar a
   usabilidade do resultado para o agente e para humano (**Dogfood**,
   `michi/SKILL.md` §Regras transversais): difícil de usar = regressar à
   DA e melhorar antes de Done; registar o julgamento na prova. Não repetir
   testes/lint de `da`. Registar comando + output/caminho numa secção
   extra `## Prova de done` no SP (fora das 8; `kf sp-validate` tolera).
   Se a prova falhar, o SP não passa a Done: reportar a falha como é.

   **SP com `gates:` no frontmatter:** correr `kf sp-gates <SP>` em vez de inferir os comandos; rc 0 = verde, 1 = gate vermelho (corrigir a causa e repetir), 2 = gate inválido/proibido (nada corre). O resumo (comando, rc, duração, últimas linhas) vai para o Report. Vermelho impede `kf sp-move ... done`. Incremental: um gate com `inputs:` (globs relativos a `cwd`, vírgulas) é saltado («cache») se comando e ficheiros não mudaram desde a última corrida verde (`~/.cache/kf/sp-gates-<id>.json`, fora do repo); gate sem `inputs:` corre sempre; `--full` ignora a cache, e `kf sp-fechar` corre sempre tudo. `prova:` (comando ou critério) é a prova de done. Sem `gates:`, mantém-se o comportamento acima.
   Consolida e referencia as provas por fase (`## Prova`, `references/michi-prova.md`).
   **E2E de fecho de árvore** (só quando este SP fecha uma árvore mãe+filhos+netos; não a cada filho): (a) mecânica, `kf sp-list --tree-closed <slug>` (rc≠0 = filho/neto por fechar, status≠pasta, dependência por cumprir ou sem `COMMIT_*.md`); (b) código entregue em `<code_root>/<projeto>`: build/typecheck/testes e um cenário e2e dos casos de uso do SP-mãe. Resultado com output no Report; falha impede propor o commit e abre correção. Detalhe: `workflow-sp-michi.md`.

- `kf sp-fechar` recusa SP com linhas de `## Reflect` por resolver (patch por aplicar, pendente); resolver cada uma (`patch aplicado`, `sem patch`, `backlog`) ou `--sem-reflect` (fica registado em `## Dispensa de reflect`).
