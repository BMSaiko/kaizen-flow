# Testes

`cargo nextest run --manifest-path rust/Cargo.toml` corre os testes Rust, que cobrem todo o código do `kf`.

Os textos das skills são verificados em `rust/kf-quality/tests/skill_texts.rs`.

## Deteção no `init` (projeto-alvo)

`kf init` nunca executa nada do projeto-alvo nem lê `.env`. Nas regras de lint (`--lints`, ver `docs/config.md`) pergunta ao git se há commits. Para os testes, lê os manifestos e grava `test.cmd` em `kaizen.config.json`: `npm test`, `pytest`, `cargo test` ou `go test ./...`. Sem testes reconhecidos não cria ficheiro; um `init` repetido nunca sobrescreve um `test.cmd` manual. Detalhe e tabela em `docs/config.md`.

## Fase de testes do michi (projeto-alvo)

`kf sp-gates --testes <repo-alvo> --sp <SP>` corre o `test.cmd` de `<repo-alvo>/kaizen.config.json` (detetado por `kf init`, ver `docs/config.md`) como gate e regista cada tentativa na secção `## Testes` do SP.

| RC | Significado |
|---|---|
| 0 | verde |
| 1 | vermelho ou timeout (`--timeout`, defeito 300 s): bloqueia o avanço |
| 2 | `test.cmd` proibido (`--force`, `git reset --hard`, segredos): nada corre |
| 3 | sem `test.cmd`: nada corre, fica um aviso no SP e o michi pergunta ao utilizador |
| 4 | `max_tentativas` falhas seguidas com `gate-falha` em `parar_se`: parar e escalar |

Só corre comandos vindos da config. Coberto por `rust/kf-sp/tests/sp_gates.rs` (sucesso, falha, comando em falta, timeout, comando proibido, registo no SP com CRLF, limites).

## CI

O `ci.yml` corre em cada PR e em push para `main`, só em Linux:

| Job | O que corre |
|---|---|
| `tests` | `cargo nextest run` (testes em paralelo) |
| `checks` | `fmt`, `clippy --all-targets`, `neutralidade`, `privacy-audit`, smoke, `kf quality`, `kf 1000x` e `ship-proof`, todos com o `kf` de desenvolvimento |

Só o `release.yml` compila em release. Antes de publicar, corre `cargo test` pelo workflow reutilizável `test.yml`. A cache do Rust só é gravada no `main`.

Outros workflows: `codeql.yml` (análise de código), `release.yml` (cria a release numa tag) e `canary.yml` (diário, ver «sp-loop reliability»).

## Catálogo EC/UC e limiar 0,9

O workflow mede a cobertura de casos: `docs/catalogo.json` é a fonte única dos edge cases (`EC-NNN`, por categoria) e dos use cases (`UC-NNN`); `docs/edge-cases.md` e `docs/use-cases.md` são gerados a partir dele (`kf catalog render`).

- Cada entrada tem `teste` = `caminho::[Classe::]nome` ou `por cobrir`. Um caso só conta como coberto se o teste existir e passar (não falha nem é saltado).
- `kf catalog --check`: valida a estrutura (IDs únicos e sem buracos, categorias com casos, testes existentes, nome do teste sem outro `ec_NNN`/`uc_NNN`) e que os `.md` estão em dia; rc 1 em qualquer problema.
- `kf catalog` (report): corre os testes ligados e imprime cobertos/total; rc 0 só com EC ≥ 0,9 e UC = 1,0 (`limiar` no JSON). `--json` para máquinas, `--no-run` conta os testes ligados sem os correr.
- Para cobrir um caso: escrever o teste, trocar `por cobrir` pelo nome real em `docs/catalogo.json`, correr `kf catalog render` e `kf catalog --check`.

## `kf quality` e branch protection

`kf quality` (`rust/kf-quality`) é o único gate de qualidade: o job `checks` do CI chama este comando (em PR com `--base origin/<base>`), e localmente corre-se o mesmo antes de abrir o PR. Etapas: ratchet, strict-diff e protegidos; falha (rc 1) em qualquer violação e lista todas as etapas vermelhas. Os testes Rust correm no job `tests`.

O `main` é protegido por um ruleset do GitHub que exige os checks `tests` e `checks`.

## Cobertura do diff

## Tipos e complexidade (ratchet)

`kf quality-ratchet` mede `ruff` (C901 com `max-complexity = 12`, PLR0911/0912/0913/0915) e `mypy` e compara com `quality-baseline.json` (`{ficheiro: {regra: n}}`). Dívida antiga passa; subir num ficheiro/regra falha (rc 1). `--atualizar` só grava quando desce (ou cria a baseline). Módulos novos: `mypy --strict` (etapas `strict` e `strict-diff` do `kf quality`); a etapa `ratchet` corre o ratchet. `ruff`/`mypy` são ferramentas de dev, sem dependência de runtime. `kf sp-gates --sugerir` passa a incluir `ruff`, `mypy` (Python) e `npx tsc --noEmit --strict` (repo TS com `tsconfig.json` sem script `typecheck`).

## Testes de falha e propriedades

- Propriedades (checkpoint/journal, estado corrompido, locks) em `kf-sp` (cargo, bytes arbitrários e truncagens); contraexemplo = bug: correção mínima no módulo dono + EC no catálogo.
- Fault injection (sinais, disco cheio, quarentena, cauda truncada, `.rec` morto, unlink preso, heartbeat) e medições de checkpoint/pré-voo em `kf-sp` (cargo).
- Nome do teste com o EC que garante (`test_ec_NNN_...`); confirmar o ID no catálogo antes de o escrever.

## Correr localmente

```
cargo nextest run --manifest-path rust/Cargo.toml   # testes Rust
kf privacy-audit .                # padrões proibidos
cargo test --manifest-path rust/Cargo.toml -p kf-sp --test sp_gates   # só a fase de testes
```

## Mutation check dos gates de um SP

`kf gate --mutate <sp|ficheiro.md> [--repo DIR] [--budget S] [--max-mutants N] [--json]` valida os `gates:` do SP: copia a árvore de trabalho para um diretório temporário (o checkout nunca é tocado), exige baseline verde, aplica mutações textuais (`==`/`!=`, `<`/`>=`, `+`/`-`, `&&`/`||`, `true`/`false`) só aos ficheiros do `escopo:` do SP e corre os gates em cada mutante. Mutante que sobrevive a todos os gates = gate fraco (rc 2). Sem `escopo:` recusa (rc 1); baseline vermelho ou falha do próprio mutator é erro (rc 1), nunca «gate bom». O orçamento (`--budget`, 600 s por defeito) e `--max-mutants` (40) dão resultado parcial explícito. O resultado fica em `~/.local/share/kaizen-flow/mutate/<slug>.json`; `kf sp-fechar` recusa fechar um SP com marcador fraco (a não ser com `--sem-prova`) até uma nova corrida passar.

## sp-loop reliability

- `rust/kf-orq/tests/sp_loop_e2e.rs`: full cycle (Doing to Done with every phase journaled), three red gates in a row never move the SP and always report `gate vermelho`, recovery on green, missing phase reported.
- `rust/kf/tests/sp_loop_fault_injection.rs` and `sp_loop_cli.rs`: faults per `kf sp-loop` command (rc, timeout, missing file, corrupt JSON).
- `.github/workflows/canary.yml`: runs both daily (05:17 UTC) and on demand; a red run is the alarm.
- Failures go to the local error log (`docs/error-log.md`); nothing leaves the machine.
