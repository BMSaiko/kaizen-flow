# Testes

`npm test` corre tudo num só comando (`rust/kf-testrun`):

1. JS: `node --test tests/*.test.js`
2. Python: `python -m pytest -q tests core/scripts` (pytest tem de estar instalado; sem ele o comando falha com mensagem clara)

Os testes usam `tmp_path`; nenhum escreve no repo (a cache de `sp-gates` é redirecionada em `test_sp_gates.py`).

## Deteção no `init` (projeto-alvo)

`kaizen init` lê só os manifestos do projeto-alvo (nunca executa nada nem lê `.env`) e grava `test.cmd` em `kaizen.config.json`: `npm test`, `pytest`, `cargo test` ou `go test ./...`. Sem testes reconhecidos não cria ficheiro; um `init` repetido nunca sobrescreve um `test.cmd` manual. Detalhe e tabela em `docs/config.md`.

## Fase de testes do michi (projeto-alvo)

`kf sp-gates --testes <repo-alvo> --sp <SP>` corre o `test.cmd` de `<repo-alvo>/kaizen.config.json` (detetado por `kaizen init`, ver `docs/config.md`) como gate e regista cada tentativa na secção `## Testes` do SP.

| RC | Significado |
|---|---|
| 0 | verde |
| 1 | vermelho ou timeout (`--timeout`, defeito 300 s): bloqueia o avanço |
| 2 | `test.cmd` proibido (`--force`, `git reset --hard`, segredos): nada corre |
| 3 | sem `test.cmd`: nada corre, fica um aviso no SP e o michi pergunta ao utilizador |
| 4 | `max_tentativas` falhas seguidas com `gate-falha` em `parar_se`: parar e escalar |

Só corre comandos vindos da config. Coberto por `core/scripts/test_sp_gates.py` (sucesso, falha, comando em falta, timeout, comando proibido, registo no SP com CRLF, limites).

## CI

O workflow reutilizável `.github/workflows/test.yml` corre `kaizen audit .` e `npm test` numa matriz Node x Python 3.10/3.13 (cache npm/pip) e é usado por `ci`, `publish` e `release`. O `ci` acrescenta o job `smoke`: `npm pack`, `kaizen init` e `kaizen audit` num diretório temporário. O artefacto de cobertura (JS nativo, Python `pytest-cov`) é gerado com `KAIZEN_COVERAGE=1`; o job `coverage` do `ci` falha abaixo do limiar (ver «Limiar de cobertura»).

## Limiar de cobertura

O limiar vive em `package.json` (`coverageThreshold`): `js.lines` (linhas, `--experimental-test-coverage`) e `python.lines` (`--cov-fail-under` do `pytest-cov`). Valores iniciais = cobertura medida em 2026-11-09, arredondada para baixo: JS 70 % (70,38), Python 90 % (90,74). `rust/kf-testrun` aplica-os só com `KAIZEN_COVERAGE=1`, por isso falha no job `coverage` e não nos testes locais normais.

Regra de subida:

- Só sobe: depois de um PR que aumente a cobertura, medir com `KAIZEN_COVERAGE=1 npm test` e subir o limiar para o novo valor inteiro, no mesmo PR.
- Nunca desce sem justificação escrita no PR.
- Verificar a falha: pôr um limiar acima do medido (p.ex. 99) e confirmar que `KAIZEN_COVERAGE=1 npm test` sai com erro.

## Catálogo EC/UC e limiar 0,9

Além da cobertura de linhas, o workflow mede a cobertura de casos: `docs/catalogo.json` é a fonte única dos edge cases (`EC-NNN`, por categoria) e dos use cases (`UC-NNN`); `docs/edge-cases.md` e `docs/use-cases.md` são gerados a partir dele (`kaizen catalog render`).

- Cada entrada tem `teste` = `caminho::[Classe::]nome` ou `por cobrir`. Um caso só conta como coberto se o teste existir e passar (pytest: não falha nem é saltado; Node: `# pass` ≥ 1 e `# fail` 0).
- `kaizen catalog --check`: valida a estrutura (IDs únicos e sem buracos, categorias com casos, testes existentes, nome do teste sem outro `ec_NNN`/`uc_NNN`) e que os `.md` estão em dia; rc 1 em qualquer problema.
- `kaizen catalog` (report): corre os testes ligados e imprime cobertos/total; rc 0 só com EC ≥ 0,9 e UC = 1,0 (`limiar` no JSON). `--json` para máquinas, `--no-run` conta os testes ligados sem os correr.
- Para cobrir um caso: escrever o teste, trocar `por cobrir` pelo nome real em `docs/catalogo.json`, correr `kaizen catalog render` e `kaizen catalog --check`.
- Linha de base (2026-11-16): EC 43/59 (0,73), UC 22/34 (0,65); rc 1 até os filhos do programa de retoma fecharem os casos em falta. Em 2026-11-19: UC 34/34 (1,0) com os testes e2e.

## Testes e2e dos use cases

`tests/e2e-use-cases.test.js` tem um teste por `UC-NNN` (nome estável `UC-NNN <objetivo>`, ligado em `docs/catalogo.json`) e um teste do fluxo normal (init → doctor → sp-new → sp-validate → sp-move → status). Cada teste corre o CLI real (`bin/kaizen.js` e os `sp-*` instalados) num sandbox de `tests/helpers/sandbox.js`:

- tmpdir com espaço e acento no caminho, `git init` e `kaizen init` prontos;
- `HOME`/`USERPROFILE` isolados e sem variáveis de painel (`HERDR_PANE_ID`, `WEZTERM_PANE`, `TMUX*`): nada toca na máquina nem abre painéis;
- transcripts de fixture para `usage`/`report`; fila, handoff e painéis só em `--dry-run`;
- retoma: UC-028 usa um processo real que segura o lock e é morto a meio (2.º processo recusado com EC-029) (`matar()`, multiplataforma).

Correr só estes: `node --test tests/e2e-use-cases.test.js` (cerca de 15 s); um caso: `node --test --test-name-pattern "UC-015" tests/e2e-use-cases.test.js`.

**Flake do sandbox no Windows** (runs 46193642379 e 46209576336, `not ok 67 - UC-020` + `EBUSY`): no Windows, um filho morto pelo `timeout` deixa a pasta do sandbox bloqueada uns segundos e o `rmSync` da limpeza falha com `EBUSY` — a limpeza subia por cima do `assert` e tapava a causa real (o filho ter estourado a verba). Não é defeito do produto: o UC-020 são 2 `git` e 163 ms medidos (`kf auditar`: 2 subprocessos), 822 ms com 8 `pytest` em paralelo; a verba é trava anti-bloqueio, não orçamento de desempenho, e o `node --test` em paralelo com `pytest -n auto` por cima é que esticou o arranque do filho. Tratado no harness desde `1689bba` (`tests/helpers/sandbox.js`, regressão em `tests/sandbox-harness.test.js`):

- verba por chamada 60 s e teto do teste 3× para ser o `correr()` a falar primeiro e dizer o quê;
- `correr()` e `lancarPy()` prefixam `out` com `TIMEOUT <ms> <cmd> <args>` (ou `MORTO <sinal>`) quando o filho não saiu por si — nunca fica só o `null`;
- `limpar()` tenta 3× com `maxRetries: 10, retryDelay: 200` e só engole transitórios (`EBUSY`, `EPERM`, `ENOTEMPTY`, `EMFILE`, `ENFILE`), com aviso (o tmpdir é apagado à saída por `rust/kf-testrun`); qualquer outro erro — caminho, permissões — continua a aparecer.

## `kaizen quality` e branch protection

`kaizen quality` (`core/scripts/kf_quality.py`) é o único gate de qualidade: o job `quality` do CI chama só este comando (em PR com `--base origin/<base>`), e localmente corre-se o mesmo antes de abrir o PR. Etapas: lint, ratchet, strict, strict-diff, testes (com cobertura e limiares de `package.json`), protegidos e cobertura-diff; falha (rc 1) em qualquer violação e lista todas as etapas vermelhas. A matriz `test` (Windows/Linux/macOS, Node 18/22, Python 3.10/3.13) continua a correr só os testes.

Branch protection do `main` (GitHub: Settings → Branches → regra para `main`), sem `--admin`:
- «Require status checks to pass before merging» + «Require branches to be up to date», com os checks `quality` e a matriz `test / test (...)`;
- «Require a pull request before merging»; «Do not allow bypassing the above settings» (inclui administradores);
- sem force-push nem apagar o `main`.
Com a regra ativa, o merge só é possível com `quality` verde: `kf pr-fechar` já não faz merge com CI vermelho.

## Cobertura do diff

O limiar global não diz se as linhas **alteradas** estão testadas. `kf sp-cobertura-diff --repo . --base main` calcula a cobertura só das linhas adicionadas (mesmo parser de diff do `kf auditar added-lines`) a partir de relatórios já gerados (`coverage/lcov.info`, JSON do coverage.py ou `coverage/python.xml` do CI) e sai com rc 1 abaixo de `qualidade.coberturaDiff` (defeito 85, ver `docs/config.md`). Ignora testes, docs, config e linhas não executáveis; ficheiros de código sem dados no relatório são avisados e não contam. Não altera os limiares globais.

## Tipos e complexidade (ratchet)

`kf quality-ratchet` mede `ruff` (C901 com `max-complexity = 12` em `ruff.toml`, PLR0911/0912/0913/0915) e `mypy` (`mypy.ini`) e compara com `quality-baseline.json` (`{ficheiro: {regra: n}}`). Dívida antiga passa; subir num ficheiro/regra falha (rc 1). `--atualizar` só grava quando desce (ou cria a baseline). Módulos novos: `mypy --strict` (etapas `strict` e `strict-diff` do `kaizen quality`); a etapa `ratchet` corre o ratchet. `ruff`/`mypy` são ferramentas de dev, sem dependência de runtime. `kf sp-gates --sugerir` passa a incluir `ruff`, `mypy` (Python) e `npx tsc --noEmit --strict` (repo TS com `tsconfig.json` sem script `typecheck`).

## Testes de falha e propriedades

- Fixtures de injeção em `core/scripts/conftest.py`: `relogio` e `tempo_falso` (relógio controlado), `falha_replace` (`os.replace` falha N vezes e depois passa); cada uma tem teste-sentinela.
- Propriedades Hypothesis (checkpoint/journal, estado corrompido, locks) portadas para `kf-sp` (cargo, bytes arbitrários e truncagens); contraexemplo = bug: correção mínima no módulo dono + EC no catálogo.
- Fault injection (sinais, disco cheio, quarentena, cauda truncada, `.rec` morto, unlink preso, heartbeat) e medições de checkpoint/pré-voo portadas para `kf-sp` (cargo).
- Nome do teste com o EC que garante (`test_ec_NNN_...`); confirmar o ID no catálogo antes de o escrever.
- Cobertura de linhas ≥ 90 % nos módulos de erro/retoma (`kf-disco`, `kf_erros` (Python) e `sp_journal`, `sp-resume`, `sp-preflight` (cargo, kf-sp)); o bloco Windows de `pid_vivo` do `kf-disco` não corre no Linux.
- fast-check (Node): sem alvo. O CLI Node só copia ficheiros (`init`, `sync`) e invoca Python; o estado (journal, checkpoint, locks) vive em Python e é coberto pelo Hypothesis.

## Correr localmente

```
npm test                          # JS + Python
KAIZEN_COVERAGE=1 npm test        # com cobertura (pytest-cov instalado)
node bin/kaizen.js audit .        # padrões proibidos
python -m pytest core/scripts/test_sp_gates.py -q   # só a fase de testes
```

## Cobertura de `core/scripts`

Todo o script tem teste dedicado, exceto os da tabela, que têm justificação.

| Script | Situação |
|---|---|
| `doc-list.py` | `test_doc_list.py` |
| `handoff_pane.py` | `test_handoff_pane.py` (argv, backend, prompt; sem painéis reais) |
| `handoff_spawn.py` | `test_handoff_spawn.py` (`run`/`sleep` falsos; só primitivas de painel — o `spawn` de SPs é coberto por `rust/kf-vault/src/cmd/handoff_spawn.rs`) |
| `handoff_pane.py` (socket) | `test_handoff_socket.py` (socket do WezTerm morto, painel inexistente; `run` injetado) |
| `context-guard.py` | hook do vault; o teste (`test_context_guard.py`; a caracterização em K é `test_context_guard_carac.py`) fica no vault porque afirma textos em português |

## Gates de design (`ui: sim`)

`core/scripts/test_ds_gates.py` cobre `ds-lint` (literal detetado, token aceite, ignorados) e `ds-verify` com um browser falso injetado (`runner`): baselines, diff acima do limiar, violações axe, rc 3 sem browser, relatório e registo no SP. Nenhum teste precisa de Playwright nem de rede.

## Mutation check dos gates de um SP

`kf gate --mutate <sp|ficheiro.md> [--repo DIR] [--budget S] [--max-mutants N] [--json]` valida os `gates:` do SP: copia a árvore de trabalho para um diretório temporário (o checkout nunca é tocado), exige baseline verde, aplica mutações textuais (`==`/`!=`, `<`/`>=`, `+`/`-`, `&&`/`||`, `true`/`false`) só aos ficheiros do `escopo:` do SP e corre os gates em cada mutante. Mutante que sobrevive a todos os gates = gate fraco (rc 2). Sem `escopo:` recusa (rc 1); baseline vermelho ou falha do próprio mutator é erro (rc 1), nunca «gate bom». O orçamento (`--budget`, 600 s por defeito) e `--max-mutants` (40) dão resultado parcial explícito. O resultado fica em `~/.local/share/kaizen-flow/mutate/<slug>.json`; `kf sp-fechar` recusa fechar um SP com marcador fraco (a não ser com `--sem-prova`) até uma nova corrida passar.

## sp-loop reliability

- `rust/kf-orq/tests/sp_loop_e2e.rs`: full cycle (Doing to Done with every phase journaled), three red gates in a row never move the SP and always report `gate vermelho`, recovery on green, missing phase reported.
- `rust/kf/tests/sp_loop_fault_injection.rs` and `sp_loop_cli.rs`: faults per `kf sp-loop` command (rc, timeout, missing file, corrupt JSON).
- `.github/workflows/canary.yml`: runs both daily (05:17 UTC) and on demand; a red run is the alarm.
- Failures go to the local error log (`docs/error-log.md`); nothing leaves the machine.
