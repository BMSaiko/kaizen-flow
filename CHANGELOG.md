# Changelog

Todas as alterações relevantes deste projeto ficam aqui.
Formato: [Keep a Changelog](https://keepachangelog.com/pt-PT/1.1.0/); versões: [SemVer](https://semver.org/lang/pt-BR/).

## [Unreleased]

### Added
- `kf usage|report` (crate `kf-usage`): porte de `usage/kaizen_usage.py` — leitura de transcripts Claude/Codex, pricing com longest-prefix e `prices.json` embutido, agregação por dia/sessão/modelo/janelas de 5 h e relatório semanal; `kaizen usage|report` passa a despachar para o binário `kf`; paridade byte a byte com o Python (28 casos) e 26 testes cargo portados de `tests/test_usage*.py`. SP `kaizenflow-rust-fora-de-scripts-2026-11-30`.
- `kf ds-verify` (crate `kf-ds`, módulo `verify`): porte de `ds-verify.py`/`ds_core.py` — PNG decode/diff, config `design`, breakpoints, browser Node por subprocesso (driver embutido via `include_str!`, seam `KF_DS_DRIVER`), lighthouse shell, relatório `json.dumps(indent=1)`; paridade `test_kf_ds_verify_parity.py` (10 casos com driver Node falso) + 7 testes cargo; `sp_gates` passa a injetar `kf ds-verify`; `.py` mantido como fallback. SP `kaizenflow-rust-ferramentas-2026-11-30`.
- `kf open-doc`, `kf quality`, `kf ship-testes-guard` e `kf herdr-spike-agent` (crates `kf-core`, `kf-quality`, `kf-orq`): portes com paridade provada (`test_kf_open_doc_parity.py`, `test_kf_quality_parity.py`, `test_kf_herdr_spike_parity.py`); `.py` mantidos como fallback. SP `kaizenflow-rust-ferramentas-2026-11-30`.
- `kf loop-state` com fuso: `parse_end` passa a hora de parede pela `TZ` do sistema, com override `--tz` no `set`; comparação de hora de parede (naive) para o dia-alvo, `+1 day` de calendário (meio-dia + 1 dia, não 86400 s) e hora inexistente (salto de primavera) segue o Python (`fold=0`, offset pré-transição estimado 3 h antes); testes de fronteira DST/mudança de dia/fuso e paridade com `loop_estado.py` (9 testes cargo cobrem os 17 do `test_loop_estado.py`).
- `kf links-check [--root DIR] [--json]`: broken-wikilink scan of a vault in Rust (port of `_links_partidos` from `sb health`, same 33 results on the real vault, 178 ms against several seconds in Python).
- `kf phase-guard`: hook PreToolUse (`Write`/`Edit`/`MultiEdit`) que impede escrever código nas fases `dr`, `dp`, `report` e `reflect` do SP da worktree (estado em `.kaizen/estado/<slug>.json`); modo sombra por omissão (`KF_PHASE_GUARD=shadow` regista em `phase-guard.log`), `enforce` devolve rc 2 com a fase na mensagem, `off` desliga; falha de leitura, ambiguidade e ramos fora de `agent/` permitem. SP, `proofs/`, `plans/` e `.kaizen/` nunca são bloqueados.
- `kf context-budget --hook`: hook PostToolUse que, após `Write`/`Edit` de `CLAUDE.md`, `AGENTS.md` ou `MEMORY.md`, avisa o agente (ficheiro e excesso em bytes) quando o limite de arranque é ultrapassado; nunca bloqueia e fica calado fora destes ficheiros.
- `pi.aviso` e `pi.handoff` (tokens absolutos) no `modelos.json`: `kf context-guard --tokens N --local` avisa a `pi.aviso` e marca `handoff` a `pi.handoff`; sem as chaves mantém 72,5 % e `max(80 %, limite-15K)`. Valores incoerentes (aviso >= handoff, handoff > contexto_efetivo) saem com rc 2. Perfil kz-basalt: `contexto_efetivo` 125000, aviso 90000, handoff 115000.
- Skill `/1000x` e crate `kf-1000x` (`kf 1000x status|step|corpus|prop|prune|speed|prove`): loop de melhoria com 4 modos decididos por gates. `corpus record|diff` (38 casos, diff 0 obrigatório); `prop check|guard` (registo bug→property test e hook pós-fix); `prune plan|gate` (corte só com cobertura, mutação e diff do corpus a rc 0); `speed record|compare` (hyperfine, ganho/regressão/gargalo); `prove check` (invariantes proven/refuted/property-tested/unproven, harness Kani `state_limit_dominates` em `kf-core` com `#[kani::unwind]`). `proptest` em `kf-core` (5 propriedades). `/auditar` documenta o encaixe.

### Changed
- `.py` fora de `core/scripts` removidos (gate python-zero): `usage/kaizen_usage.py` (portado para `kf-usage`), `tests/test_usage.py` e `tests/test_usage_hardening.py` (portados para `rust/kf-usage/tests/`), `tests/test_orfaos.py` (portado para `rust/kf-quality/tests/orfaos.rs`), `docs/assets/build-diagrams.py` (removido: assets SVG versionados, CI não regenera; `CONTRIBUTING.md` atualizado) e `usage/prices.json` (embutido no crate); `quality-baseline.json` e `tests/core-consistency.test.js` alinhados; decisões em `docs/rust-migracao.md` §Fora de core/scripts. SP `kaizenflow-rust-fora-de-scripts-2026-11-30`.
- `kf_ponte.py` removido (ponte JSON v1 morre no python-zero): consumidores só os 2 testes CLI, repontados para `test_parity._kf_bin`; linha sai de `docs/rust-migracao.md` (padrão `kf_shim`), `python_legado.txt`/`strict_modules.txt` alinhados. Lote de ferramentas do SP `kaizenflow-rust-ferramentas-2026-11-30` fechado na tabela: `ds-verify.py`/`ds_core.py` `rust`; `parity.py` fica Python com nota (harness de paridade, sai no python-zero); `kf-bench.py`/`kf_rust_latencia.py`/`kf_rust_metricas.py` com nota ADR 0014 §4 (instrumento de medição).
- `loop_estado.py`, `kf_nomes.py`, `painel_backend.py`, `handoff_pane.py` e `handoff_spawn.py` marcados `rust` em `docs/rust-migracao.md` (sha256 + notas de paridade: mapeamento por testes, não 1:1; `Herdr::send` fica com o defeito do trait — envio confirmado vive em `handoff_pane::send_confirmed`, igual ao Python que roteia herdr por `_send_line`); os `.py` ficam como fallback até os consumidores Python fora do âmbito serem portados (`loop_estado.py`/`kf_nomes.py` sem importadores, removidos após CI verde); `docs/contratos-orquestracao.md` atualiza o grupo handoff/painel.
- ADR 0014 (`docs/adr/0014-tudo-para-rust.md`): tudo migra para Rust; a exceção de caminho quente dos ADR 0008/0009 fica revogada (marcados «Substituído por 0014», texto original intacto). `docs/rust-migracao.md` alinhado: as notas «fica python» trocadas por «a portar — SP <dono>» (`kaizenflow-rust-libs-quentes`, `kaizenflow-rust-ciclo-sp`, `kaizenflow-rust-paineis-handoff`, `kaizenflow-rust-ferramentas`), `grep -ci 'fica python'` = 0; nada marcado `rust` (SP `kaizenflow-rust-adr-emenda-2026-11-30`).
- `kf doc-list`/`kf doc-move`: sem `--root`, a raiz passa a resolver-se pela função partilhada `kf_wt::root::repo_root` (`KF_ROOT` → git toplevel → marcador do repo) + `docsRoot` de `kaizen.config.json` (defeito `knowledge/projects`, como no Python antigo), em vez de `cwd + docsRoot`, que partia de qualquer subdiretório; fora de um repositório, erro claro e rc 2 (igual a `kf sp-list`); `kf-sp::sp_report::repo_root` passa a delegar na função partilhada e o `toplevel()` duplicado é removido (`sp-estado`/`sp-find`/`sp-new`/`sp-report` usam `kf_wt::root::git_toplevel`); `repo_root` (com o fallback de marcador) passa a resolver também `kf sp-list` fora de git, com teste; os restantes chamadores de `kf-sp::sp_report::repo_root` (`sp-fechar`, `sp-move`, `sp-aprovar`, `sp-envelhecer`, `sp-execucao`) herdam o mesmo fallback de marcador fora de git (antes devolviam `None`/"." nesse caso), com teste em `sp_report` e `kf-wt::root`; fixtures de paridade ganham casos sem raiz (marcador, `KF_ROOT`, fora de repo, cwd em subdiretório), o runner `parity.py` ganha `cwd` e `isolar` (casos fora-de-repo correm fora de qualquer repo/marcador) e o skip obsoleto de `test_kf_doc_parity.py` desaparece.
- `kaizen catalog` delega no `kf catalog` (`dispatchRust("catalog", ...)`, sem Python nem `mise`): `catalog/kf_catalogo.py` e `tests/test_kf_catalogo.py` removidos, os 31 testes Python migrados para `rust/kf-catalog/tests/catalog_model.rs` (26, incl. execução real de pytest e node) e `repo_catalog.rs` (5, sobre o `docs/catalogo.json` real, substituem a paridade py-vs-rs); `tests/catalog.test.js` ganha o teste de delegação (argumentos e rc); cobertura mantida em EC 57/57 e UC 37/37; cabeçalho dos `.md` gerados passa a `kaizen catalog render`; `quality-baseline.json` e `testes_aposentados.txt` atualizados.
- `rust/kf-vault/src/spcore/` removido por inteiro (-5981 linhas, 16 módulos duplicados de `kf-orq`/`kf-sp`/`kf-config`): `sp_progresso` passa para `kf-orq`, `handoff`, `sp-handoff` e `handoff-resume` usam `kf_config`, `herdr_ops` usa `kf_orq::proc`, e `kf_sp::pytext::repr_laxo` guarda o `py_repr` sem escapar `<0x20`; saída da fixture idêntica à base e 73 testes duplicados apagados (todos com par homónimo).
- `kf auditar` deixa de marcar `fn eval(`/`fn exec(` como `eval/exec dinâmico` e de contar padrões de injeção dentro de literais de string em `.rs` (3+3 testes em `kf-quality/tests/exec_definition.rs`).
- `kaizen_engine.py`, `test_kaizen_engine.py`, `test_kf_engine_paridade.py` e `doc_ops.py` removidos (ADR 0013, autorização explícita do BMS em 2026-12-08): a API do motor já tinha porta completa em `kf engine` (`frontmatter`, `frontmatter-lines`, `campos`, `bloco`, `seccao`, `list`, `permitir`, `rewrite`, `autorizacoes`, `precisa`, `relocate`) e o contrato ficou congelado em `test_kf_engine_golden.py` + `fixtures/golden-kf-engine/` (118 casos gerados com o Python vivo e verificados contra `kf engine --json` no gerador); `doc_ops.py` não tinha importadores e já era coberto por `kf-doc` e `kf-vault::cmd::doc_ops`; `testes_aposentados.txt` ganha as duas entradas justificadas, `python_legado.txt`/`strict_modules.txt` perdem as linhas, `docs/rust-migracao.md` marca as duas `rust`, EC-013 reponta para `test_kaizen_loader.py::test_erro_no_modulo_nao_deixa_nome_registado` e `test_kaizen_loader.py` passa a negar a existência do motor e a ausência de importadores.
- `handoff_spawn.py` ficou só com as primitivas de painel (`_spawn_pane`, `_pronto`, `_wait_prompt`, `_send_line` + re-exports `HandoffError`/`detect_backend`/`run_hidden`, 220 → 54 LOC): o `spawn` de SPs em painéis (`_spawn_um`, `_spawn_herdr`, `_confirmar_submissao`, `_nomear`, `_adiado`, `_claude_cmd`, `_claude_base`, `_nivel_sp`) foi removido por já viver no `kf sp-handoff --spawn` (`rust/kf-vault/src/cmd/handoff_spawn.rs`, 20 `#[test]`, mesmo JSON e mesmo `/michi --auto`); o `pendentes.py` do vault passou a chamar `kf sp-handoff --spawn --json` e `test_handoff_spawn.py` foi podado às primitivas (o caso EC-017 continua vivo sobre `_send_line`), com entrada em `testes_aposentados.txt`.
- `handoff_resume.py` e `test_handoff_autoconsumo.py` removidos: a porta `kf handoff-resume` (`rust/kf-vault/src/cmd/handoff_resume.rs`, 7 testes, retoma de loop em `loop_state::resume_order`) já cobria o hook SessionStart, que o vault chama como `kf handoff-resume`; `python_legado.txt` e `strict_modules.txt` perdem a linha, `testes_aposentados.txt` ganha a entrada e o ADR 0012 é emendado (inversão autorizada pelo BMS em 2026-12-08).
- `load`, `load_path` e `_pastas_irmaos` saíram do `kaizen_engine` para o novo `kaizen_loader` (o importador dinâmico de `.py` irmãos não tem porta Rust): os 14 importadores do repo passam a importar o `kaizen_loader`, o motor fica só com frontmatter/leitura/`relocate`, e a remoção do `kaizen_engine` deixa de depender do carregador; `python_legado.txt`, `strict_modules.txt` e a tabela de `docs/rust-migracao.md` ganham a linha do módulo novo.
- `sp-envelhecer.py` e `auto_commit.py` portados para Rust (`kf sp-envelhecer`, módulo `kf-sp::sp_envelhecer`; `kf auto-commit`, módulo `kf-git`): subida de prioridade por idade (`STEP_DAYS=14`, `P3→P2→P1`) idempotente por `priority_base`, selo diário e commit automático no `--hook`, e os 4 caminhos de estado do `commit_push` com `Runner` injectável, argv congelado e prazo de 120 s só no `push`; `sp-envelhecer.py`, `auto_commit.py` e `test_sp_envelhecer.py` removidos, `python_legado.txt` perde as duas linhas por aprovação explícita do BMS, e os hooks de arranque do vault (`SessionStart`, `notes-hook.py`) passam a chamar o `kf`.
- `sp_leitura.py` removido: `bloco`, `frontmatter`, `campos`, `seccao` e `ler` passam para o `kaizen_engine` (testes em `test_kaizen_engine.py`), e `handoff_spawn.py` e `test_kf_engine_paridade.py` deixam de o importar; `da-stop` já era Rust-only. A porta do `kf` não muda (`kf engine frontmatter/campos/bloco/seccao`).
- `kf-vault::cmd::context_guard` removido (o duplicado inalcançável do `kf context-guard`, fora da `LISTA` e do dispatch desde o PR #364): o `obj` dos hooks passa para `kf-vault::json` e `ask-guard`, `ask-loop-block`, `ask-timeout`, `avisos-hook` e `skill-fase-aviso` passam a `crate::json::obj`; a linha de `context-guard.py` em `docs/rust-migracao.md` deixa de anunciar um fallback `.py` removido em `659c8ab`.
- `kf herdr <method> [json]` expõe o `HerdrOps` do `kf-orq` (protocolo JSON `{ok,result}`/`{ok:false,code,message}`); `painel_backend.py` e `handoff_spawn.py` chamam-no por `run_hidden`, e `herdr_ops.py`, `herdr_fake.py` e `test_herdr_ops.py` foram removidos (casos portados para Rust).
- `wez` portado para Rust (`kf wez`, módulo `kf-vault::cmd::wez`): paridade com golden do Python (94 casos: pane, send, read, layout, cfg) e `wez.py` e `test_wez.py` removidos.
- `sp-revisor` portado para Rust (`kf sp-revisor`, módulo `kf-vault::cmd::sp_revisor`): paridade com golden do Python (21 casos, rc 0/1/2/3) e `.py` e `test_sp_revisor.py` removidos.
- `sp-new.py`, `sp-validate.py`, `sp-resumo.py` e `kaizen_engine.forbidden` delegam no `kf` (`kf sp-new`, `kf sp-gates-parse`, `kf sp-forbidden`); `kf sp-new --date` para slugs reproduzíveis; paridade Python↔Rust em 28 casos; `sp-new.py` e `sp-fechar.py` mantêm `load("sp-gates")` até ao SP sp-fechar.
- `sp-provas` portado para Rust (`kf sp-provas`, módulo `kf-sp::sp_provas`): pacote `provas.json`, SVG de diagrama e gates, validação, `--imagem` e `--validar`; paridade byte a byte em 28 casos; o `.py` fica até ao fecho do SP sp-fechar.
- `sp-gates` portado para Rust (`kf sp-gates`, módulo `kf-sp::sp_gates`): gates do frontmatter com cache sha256 partilhada com o `.py`, `--repo`, `--perfil`, `--sugerir` e `--testes`; paridade byte a byte em 43 casos; o `.py` fica até ao fecho do SP sp-fechar.
- `sp_journal`, `sp-preflight` e `sp-resume` portados para Rust (`kf sp-journal`, `kf sp-preflight`, `kf sp-resume`, crate `kf-sp`) e removidos; `kaizen resume|preflight` chamam o `kf`; os handlers de sinal (SIGINT/SIGTERM/SIGHUP, fecho da consola Windows) vivem em `kf sp-journal hold`; o hook `skill-fase-aviso` reconhece `kf sp-journal inicio`.
- `dp`: portar um script exige ler o script completo e listar as dependências antes de dimensionar.
- `sp-move.py` e `sp-report.py` portados para Rust (`kf sp-move`, `kf sp-report`, raiz pelo git toplevel do cwd) e removidos, sem shim; `sp-fechar.py` chama `kf sp-move`. `kf link` (e `kf_link.py`) sem `--vault` liga a worktree do cwd, não o checkout principal.
- Os 12 scripts `em-migração` passam a `rust` (sha256 na tabela de `docs/rust-migracao.md`): o `.py` delega no `kf` por `core/scripts/kf_shim.py` e cai no corpo Python sem binário, com `KF_RS=0|off` ou argv não coberto; `sp_fila_*` (bibliotecas) só mudam de estado. O fallback Python sai no SP `remocao-fallback`.
- Bibliotecas `kaizen_config`, `modelos` e `sp_disco` ficam em Python por decisão registada (ADR 0008): a paridade dos crates `kf-config`/`kf-modelos`/`kf-disco` existe na fronteira CLI (`kf config|modelos|disco --json`, 12 casos), não na API dos módulos, e os ~31 importadores Python estão em caminho quente. Nenhuma linha da tabela de `docs/rust-migracao.md` passa a `rust`, nenhum `.py` vira shim do dispatcher e nenhuma remoção é feita sem autorização do BMS; `KF_RS=modelos` continua a delegar só `cli_args`.

### Removed

- **Python removido por completo (python-zero).** SP `kaizenflow-nativo-python-zero-2026-11-29` (programa-mãe `kaizenflow-rust-nativo-2026-11-29`): todos os 40 `.py` de `core/scripts` (scripts, testes e `conftest.py`) e as listas `python_legado.txt`/`python_portado.txt`/`strict_modules.txt` removidos; política **zero `.py`** na guarda `kf-quality::rust_migracao` (falha com qualquer `.py` e com qualquer linha da tabela que não seja `rust`); `docs/rust-migracao.md` em estado final com a secção «Remoção do Python (python-zero)»; CI só-cargo (`cargo test`, `cargo clippy -D warnings`, `cargo fmt --check`) sem setup-python/pytest/ruff/mypy; preflight (`kf sp-preflight`) deixa de exigir Python no PATH; `kf release` usa clippy no lugar de ruff; `kf-testrun`/`kf-quality` toleram zero `.py`; catálogo (`docs/catalogo.json`) remapeado para testes Rust; testes portados para `cargo test` (6 de `test_kf_ship_testes_guard.py`, EC-003/013/016/055 com testes Rust novos) com entradas em `testes_aposentados.txt`; README/CONTRIBUTING sem Python; ADR 0014 emendado. O vault ficou dono de `kaizen_loader.py`, `painel_backend.py` (mínimos) e `conftest.py` fora do repo.

### Fixed
- O parser de gates (`comando` em `rust/kf-sp/src/gates.rs`) passou a remover aspas externas pares do valor `cmd:`, coerente com `valor_limpo` do frontmatter: um gate YAML com aspas (ex.: `- cmd: "! git grep ..."`) chegava literal ao `sh -c` e falhava com rc 127 (a string inteira tratada como nome de programa). Coberto por `comando_remove_aspas_externas` e `parse_gates_remove_aspas_externas` (aspas duplas/simples, internas, sem aspas). SP `kaizenflow-parser-gates-aspas-2026-12-12`.
- Os testes de `kf-vault::spcore::sp_progresso` passaram a usar um diretório temporário único por chamada (`tmp(name)` com contador atómico além do pid): `progresso_ec_037_accented_title_and_path_written_as_utf8` e `progresso_utf8_crlf_bytes_preserved` partilhavam `tmp("utf8")` e o mesmo `coração-é.md` em threads do mesmo processo, o que dava falha intermitente («SP sem frontmatter») no `cargo test --workspace`.
- `kf context-guard` voltou a aceitar `--tokens N [--limit N | --local] [--handoff]` no `kf-core` (o ramo que os interpretava estava no duplicado inalcançável do `kf-vault`, fora da dispatch): o hook do pi (`core/pi/extensions/kf-context.ts`) recebia rc 2 (`opção não suportada: --tokens`) e os dois `catch {}` mudos engoliam-no, por isso o aviso de contexto e o steer do handoff aos 72,5 % nunca disparavam. A extensão passa a notificar uma única vez que o aviso ficou desligado. Perfis por limite: Claude Code (hook) `DEFAULT_LIMIT`/`LOOP_LIMIT` 125000 → 115000 com aviso a `max(80 %, limite − 15000)` = 100000; pi (`--tokens --local`) limite = `pi.contexto_efetivo` do `modelos.json` e `--handoff` marca `handoff` aos 72,5 % dele. `--local` sem `KF_MODELOS_JSON` resolve `<vault>/.claude/modelos.json`; config em falta ou inválida sai com rc 2 em vez de silencioso. Docs: `context-guard.py` → `kf context-guard`, e o `KAIZEN_CONTEXT_LIMIT` que o README anunciava nunca foi lido por ninguém (só `CLAUDE_CONTEXT_LIMIT`).
- `kf 1000x speed record` ganhou a seam `--hyperfine CMD` (default `hyperfine`), à imagem do `--cargo` do `prove check`, e a usage do `record` passou a mostrá-la: os testes de `speed` mediam com o `hyperfine` do sistema, por isso no CI (`rust (ubuntu-latest)`, sem hyperfine) `record_measures_with_hyperfine_and_compare_roundtrips` falhava com `No such file or directory (os error 2)` e `record_refuses_a_command_that_exits_nonzero` era verde por engano (a falta do binário também dava rc 1). Os dois passam um falso `#!/bin/sh` pela seam (o que escreve o JSON no `--export-json` e o que sai com rc 3, cuja stderr é agora verificada), `record_measures_through_the_hyperfine_seam` cobre o argv e o JSON gravado e `record_fails_when_the_hyperfine_binary_is_missing` cobre o binário em falta; o helper partilhado `rust/kf-1000x/tests/common/mod.rs` (usado também pelos falsos `cargo` do `prove`) executa o script até ele sair do estado `Text file busy` (`ETXTBSY`, raça do kernel entre o `write` e o `execve` com inodes reciclados, ~5 % dos runs a 8 threads). Um teste que só passa quando a ferramenta está instalada não é gate.
- `kf 1000x speed record` deixou de usar `--ignore-failure` do hyperfine: um comando com saída ≠ 0 (ex.: `kf sp-list` sem `--root`) gravava a mediana do erro rápido como se fosse trabalho real; agora é recusado com rc 1 e o nome do comando. Teste `record_refuses_a_command_that_exits_nonzero`.
- `kf sp-move --root` deixou de consultar o `KF_ROOT` do ambiente para escolher o repo: com `--root` explícito o repo passa a ser o toplevel do git desse caminho (ou o próprio caminho fora de um repo), como já fazia a cópia `kf-vault`; dentro do `kf sp-fechar`, que exporta o `KF_ROOT` da worktree, o `sp-move` lia a guarda de claims do vault real a partir de um fixture, criava `sb-claims/*.lock` no `.git` do repo e deixava `kf-orq/tests/sp_move.rs::cli_flags` vermelho com claims órfãos de ramos de sessões anteriores. Regressão em `rust/kf/tests/sp_move_agent.rs` (`explicit_root_ignores_kf_root_when_deciding_claims`).
- Os testes unitários de `kf-wt::redirect` deixaram de depender do `KF_WT_REDIRECT` do ambiente: chamam `redirect_in(…, already)` com a flag explícita, em vez do `redirect()` que a lê do ambiente; com o `kf sp-fechar` a exportar a flag nos gates, 5 de 13 testes do crate falhavam só dentro do fecho.
- Os testes de integração Rust que lançam o binário `kf` deixaram de herdar `KF_ROOT`, `KF_WT_REDIRECT` e `KF_BIN` do ambiente: com o `kf sp-fechar` a exportar o `KF_ROOT` da worktree nos gates, os `rust/kf/tests/*.rs` resolviam a raiz do vault fora do fixture e falhavam (`sp_move_agent`: 5 de 7 vermelhos só dentro do `sp-fechar`); cada `Command` faz agora `env_remove` dessas três variáveis.
- `kf sp-fechar`/`sp-move`/`sp-aprovar`/`sp-execucao` deixam de se redirecionar em ciclo quando o SP declara `repo:`: o filho passa a receber `KF_WT_REDIRECT=1` (o `redirect` sai logo se a flag já existir) e a raiz do vault passa a ser o `KF_ROOT` da worktree, senão o toplevel do git (`repo_root()`); antes o filho via o checkout principal e relançava-se a si próprio sem limite (fork-bomb de milhares de processos).
- Testes e2e no Windows deixaram de ver a causa tapada pela limpeza do sandbox: `limpar()` tenta 3× com `maxRetries: 10, retryDelay: 200` e só engole transitórios (`EBUSY`, `EPERM`, `ENOTEMPTY`, `EMFILE`, `ENFILE`), com aviso; `correr()`/`lancarPy()` escrevem `TIMEOUT <ms> <cmd> <args>` (ou `MORTO <sinal>`) na saída quando o filho não saiu por si; verba por chamada 30 s → 60 s e teto do teste 3× para o harness falar primeiro. O flake está registado em `docs/testes.md` e os três comportamentos têm regressão em `tests/sandbox-harness.test.js`.
- `kaizen sync --from-vault` já não apaga peças de `core/` que o vault não tem nem deixa dados pessoais em `core/`: atualiza só peças existentes nos dois lados (novas com `--only <caminho>`), recusa dados pessoais, árvore suja e o checkout principal, e `--dry-run` lista o que mudaria e as remoções evitadas.
- `kaizen audit` deixou de varrer `coverage/`: os relatórios gerados pelo `npm test` e pelo `kaizen quality` trazem nomes de testes entre parênteses retos duplos, que davam falsos `wikilink` no gate; a diretoria já está no `.gitignore` ao lado de `target/`.

### Added
- Fecho da migração Rust: `kf_rust_metricas.py` (loc, subprocess, refs, teste por script), `kf_rust_latencia.py` (mediana `.py` vs `kf`, 6×-57×), `docs/rust-migracao-relatorio.md` e 7 ADRs em `docs/adr/` (`painel_backend`, `wez`, `sp_vigia`, `kf_factory`, `handoff*`, `herdr_*`, `kf_term_*`: todos ficam em Python).
- Guarda de casos indesejados `core/scripts/kf_guard.py` (hook PreToolUse do adapter claude e `kf_guard.py diff` como gate): bloqueia, com a razão, alterar ficheiros de `protectedFiles` (`kaizen.config.json`; override só com `KAIZEN_ALLOW_PROTECTED=<razão>`, registado em `~/.claude/kaizen-guard.log`), ler segredos, force-push, `--admin`, merge com CI não verde, tag/publish locais e escrita fora do repo; `test_kf_guard.py` tem um teste por caso.
- `kaizen quality` (`core/scripts/kf_quality.py`): gate único local e CI (lint, ratchet, mypy strict, testes com cobertura, guarda de testes protegidos, cobertura do diff); o CI passa a ter um só job `quality` (substitui `lint`, `typecheck`, `quality` e `coverage`) e a branch protection do `main` está documentada em `docs/testes.md`.
- Skills `resume` (`/resume`: `kaizen resume [slug] [--from FASE]`, `--restart` só com confirmação) e `preflight` (`/preflight`: ler primeiro, `--fix` um comando seguro de cada vez), instaladas por todos os adapters (UC-046, UC-047).
- Skills `vision` (`/vision`: `kaizen vision init|validate|resumo|decompor` com aprovação do resumo antes de decompor) e `release` (`/release`: `kf_release.py plan|prepare`, merge por `kf-ship`, `publish --confirmo` só com o «sim» humano), instaladas por todos os harnesses e sincronizadas para o vault; a pausa `release` da factory aponta para a skill.
- Release assistida: `kf_release.py plan|prepare|publish` (bump semver pelos commits convencionais, CHANGELOG `[Unreleased]` -> `[x.y.z]`, branch `agent/release-x-y-z`, gates e PR sem merge); `publish` só com `--confirmo` e só empurra a tag (nunca reescreve tags, o npm publish fica no workflow); a factory pausa no marco com release e aponta para ele.
- Skill `kf-ship` (`/kf-ship`): leva o ramo ao merge com guarda «testes como contrato» (`core/scripts/kf_ship_testes_guard.py`: teste apagado ou com menos asserts = rc 1, sem testes = rc 3), review-ciclo, PR reutilizado ou aberto por `pr-fase` e merge por `pr_fechar` só com verde e método `worktree-pr`.
- `kaizen factory run|status|stop <projeto>` (`core/scripts/kf_factory.py`, `/factory`): loop autónomo VISION -> backlog -> fila -> gates -> merge (só CI verde) -> reflect, com orçamento, pausas limpas, retoma e lock por projeto.
- Gates de design para SPs `ui: sim`: `ds-lint.py` (literais de cor/espaçamento/tipografia fora dos tokens, `ficheiro:linha`) e `ds-verify.py` (axe WCAG 2.2 AA, screenshots em 3 breakpoints vs `design/baselines/`, orçamento Lighthouse opcional; rc 3 sem browser, nunca verde); `sp-gates --repo` injeta-os só com `ui: sim`; `kaizen ds lint|verify`.
- Perfil `qualidade` em `kaizen.config.json` (`bloqueantes`, `consultivos`, `fases`): `sp-gates --repo` junta-o aos gates do SP (consultivos só registam), `sp-gates --perfil` sugere-o por tipo de repo e `pr_fechar` não faz merge com gate bloqueante vermelho nem sem pentest/review verdes (SP `bloqueado` com motivo).
- Ratchet de tipos e complexidade: `kf quality-ratchet` (ruff C901/PLR + mypy vs `quality-baseline.json`), `mypy.ini`, `max-complexity = 12`, jobs CI `quality` e `typecheck`; `sp-gates.py --sugerir` inclui `ruff`, `mypy` e `tsc --noEmit --strict`

### Fixed
- `handoff --spawn` (herdr) confirma a submissão: se o `agent prompt` deixar o `/michi` no prompt sem Enter, repete o Enter e falha com erro claro se nunca submeter.

## [0.4.0] - 2026-11-23

### Added
- Motor herdr do `sp-fila`: núcleo sobre herdr (`--motor herdr`, subcomandos, retoma), vigia por eventos com metadata «fila n/N · vagas» (sem toasts nem prefixos) e e2e real em sessão isolada (2 projetos, 3 painéis, retoma).
- `herdr_ops` como único sítio da CLI herdr (`HerdrBackend` delega); spike `agent start/prompt/wait`.
- O motor herdr passa a defeito no `sp-fila`; o antigo fica como fallback (`--motor antigo`). `sp-fila` corre só em painel (sem ramo sequencial nem limite por orçamento).
- `sp-handoff --spawn` usa `herdr_ops` (agente + prompt); docs do `/sp-fila` herdr-first.
- `sync`: pastas em `dirs` no manifesto e `fakeVault` gerado dele; `avisos_caixa`, aviso do `sp-autor` e vigia por pasta da fila trazidos do vault.

### Changed
- Simplificação: `a + [b]` passa a `[*a, b]` (RUF005) e variáveis desempacotadas por usar levam `_` (RUF059); sem mudança de comportamento.
- Refactor sem mudança de comportamento: `main`/funções longas divididas em passos nomeados em `sp-handoff`, `sp-fila`, `sp-new`, `sp-move`, `sp-fechar`, `sp-resume`, `sp-preflight`, `sp-provas`, `sp-validate`, `sp-organize`, `sp_fila_execucao`, `kf_catalogo` e `wez` (menos avisos ruff PLR0912/PLR0915).
- Simplificações do `ruff` (`removeprefix`, variáveis por usar, espaços e linhas em branco).
- Removidos `sp-rever` e `sp_veredicto`; `sp-autor` e `sp-revisor` sincronizados com o vault; 5 exports sem uso tirados.
- Testes: `BIN` e `kaizen()` partilhados em `helpers/sandbox.js`, corrida de lock sem sleep, timeouts de 0,3 s nos gates.
- CI: `push` só em `main`, PRs correm uma vez, cancela corrida anterior, `audit` antes do PR; job `lint` com `ruff.toml`.
- CI: a combinação ubuntu/node 22/python 3.13 deixa a matriz `test` (já corre no job `coverage`).

### Fixed
- `handoff --spawn` repete o prompt até o agente ser detetado; o handoff espera que o painel fique livre antes de escrever `/clear`, ignora a sugestão «Try» do prompt vazio e regista erros do envio.
- Vigia usa o estado da fila-mãe, não o `fila.json` dos painéis; `sp-fila` sequencial com worktree e vigia; `--parar` limpa filas órfãs.
- Loops só afetam a sessão dona (`session_id` + `CLAUDE_PID`).
- `sync`: limites de palavra nas regras do `agentSlug`; testes de JSON inválido; portar peças do vault e ponto único de processos.
- Testes: temporários por execução em pasta própria (`/tmp` esgotava os inodes), `loadCore` ignora caches, EC-043 tolera leitura corrompida transitória no Windows.
- `SECURITY.md` e `.github/workflows/ci.yml` estavam em ISO-8859-1; passam a UTF-8.

## [0.3.0] - 2026-11-19

### Added
- `kaizen catalog [render|--check|--json|--no-run]`: catálogo numerado de edge cases (`EC-NNN`, 7 categorias) e use cases (`UC-NNN`) em `docs/catalogo.json`, cada um ligado ao teste que o cobre; gera `docs/edge-cases.md` e a coluna `ID` de `docs/use-cases.md` e mede a fração coberta (rc 0 só com EC ≥ 0,9 e UC = 1,0). Linha de base: EC 0,73, UC 0,65.
- `kaizen demo [--keep]`: corre o ciclo SP (init, sp-new, Doing, gates, Done, report) numa pasta temporária; gravação em `docs/assets/demo.cast`.
- Adapters `opencode`, `cursor` e `gemini` em `kaizen init/doctor --harness` (o `gemini` converte os comandos para `.gemini/commands/*.toml` e anuncia-se em `GEMINI.md`).
- `context-guard.py` mede rollouts do Codex (`event_msg/token_count`); `KAIZEN_CONTEXT_LIMIT` (alias `CLAUDE_CONTEXT_LIMIT`); sem `transcript_path` usa o rollout mais recente em `KAIZEN_CODEX_ROOT`. `kaizen doctor --harness codex` diz se o hook está ligado (`--codex-config`).
- Painéis por backend: interface única (`painel_backend.py`) com `wezterm`, `tmux` e `background` (processo com log, estado por PID), escolhida por `painelBackend` no `kaizen.config.json`; `sp-fila`, a vigia e `sp-handoff --spawn` só falam com ela.
- Sem backend utilizável, `sp-fila --concorrencia` avisa o que falta e corre em série.
- `sp-list --tipo dr|dp` e `sp-move --tipo dr|dp` (lógica em `doc_ops.py`); `sp-list` mostra no arranque, em dry-run, o que `sp-envelhecer` subiria (`--sem-envelhecer` desliga); `sp-new` aceita `--ficheiros/--horas/--risco` e usa `sp-escalao` quando falta `--priority`.
- `test_orfaos.py`: falha e lista todo script de `core/scripts` sem chamador fora de `commands.md`, `agent-commands.md` e CHANGELOG.

### Changed
- Simplificação: `try/except/pass` passa a `contextlib.suppress` em `sp-move`, `sp-rever`, `sp_escalada` e `sp_disco` (ruff SIM105), sem mudança de comportamento.
- Refactor do vault chega ao `core/`: regras das skills `da`, `dr`, `dp` e `super-prompt` passam a apontar para um só dono (`AGENTS.md`, `michi-modo-auto.md`); sync, testes e audit verdes.

### Deprecated
- `doc-list.py` e `doc-move.py` ficam como aliases finos obsoletos de `sp-list --tipo` e `sp-move --tipo`, durante pelo menos uma versão.

### Decided
- `sp-metricas` fica: é chamado por `sp-move` em `done` e por `sp-fila`. `skill-cut` fica: é ferramenta manual de refactor de skills, referida no `SKILL.md` do michi e coberta por testes; remover não reduz superfície útil.

## [0.2.0] - 2026-11-08

### Changed
- Refactor de `bin/`: um só predicado de seleção do sync (`plan()` e `owns()`), `SCRIPT_NAMES`/`SKIP` em `bin/sync-manifest.json`, lançamento do Python (`-I -B`, `PYTHONDONTWRITEBYTECODE`) e `homedir` em `bin/env.js`; sem mudança de comportamento (`core/` idêntico).
- CI: workflow reutilizável `test.yml` (matriz Node x Python 3.10/3.13, cache npm/pip) usado por `ci`, `publish` e `release`.

### Added
- `kaizen init` deteta o comando de testes do projeto-alvo (`npm test`, `pytest`, `cargo test`, `go test ./...`) e grava `test.cmd` em `kaizen.config.json`, sem sobrescrever valores manuais.
- Fase de testes do michi: `sp-gates --testes <repo> [--sp SP]` corre o `test.cmd` como gate, regista tentativas em `## Testes` e respeita `max_tentativas` (rc 3 sem `test.cmd`, rc 4 no limite); o sync inclui `da-stop.py`.
- Docs: `docs/testes.md` cobre deteção, fase de testes, CI e execução local; `docs/config.md` e `docs/commands.md` atualizados.
- CI: job `smoke` (`npm pack` + `kaizen init` + `kaizen audit` num diretório temporário) e artefacto de cobertura (JS nativo, Python `pytest-cov`; `KAIZEN_COVERAGE=1 npm test`), sem limiar bloqueante.

## [0.1.1] - 2026-11-05

### Added
- Publicação no npm (`npx kaizen-flow`): metadados do pacote e workflow `publish` por tag com provenance.


## [0.1.0] - 2026-11-05

Primeira release do kaizen-flow (histórico desde 2026-10-22).

### Added
- Pacote multi-harness com adapters e CLI `kaizen` (`init`, `sync`, `audit`, `usage`).
- Fases do ciclo michi no pacote: `pentest`, `review-ciclo` e `pr-fase` (skill, script e gate).
- Motor único `kaizen_engine`, parametrizado por `kaizen.config.json` (`userName`, `spRoot`).
- `sp-fila` com orquestrador de saída curta, execução paralela e orçamento por programa (`--programa`).
- `sp-estado`, `sp-fechar`, `sp-metricas` e `sp-escalao`; `sp-gates` salta gates verdes com inputs inalterados.
- Pré-aprovação no SP (`permitir`, Decisões, `precisa_perguntar`), escopo por SP e gates no frontmatter.
- Hooks de ciclo de vida (`kaizen_hooks`) e `kf_errlog`, que regista falhas dos `sp-*.py` em JSONL.
- `sync --check` para detetar um `core/` desatualizado.

### Fixed
- `kaizen sync` copia `.claude/modelos.json` para `core/.claude/` e os adapters instalam-no em `.claude/` do projeto: sem ele `sp-fila --concorrencia` parava com «sem modelo» (24 falhas em `test_sp_fila_paralelo.py`).
- Testes de handoff simulam o texto no prompt (o envio confirma-o antes do Enter).
- Runner de testes portável (Node 18 no Windows não expande globs).
- Handoffs sem consola a piscar no Windows (`CREATE_NO_WINDOW`).
- Testes e caminhos POSIX independentes do ambiente e do WezTerm no CI.
- `sync` copia as fixtures do `sp-fila`; fixture sem literais de caminho Windows.

[Unreleased]: https://github.com/BMSaiko/kaizen-flow/compare/v0.4.0...HEAD
[0.4.0]: https://github.com/BMSaiko/kaizen-flow/compare/v0.3.0...v0.4.0
[0.3.0]: https://github.com/BMSaiko/kaizen-flow/compare/v0.2.0...v0.3.0
[0.2.0]: https://github.com/BMSaiko/kaizen-flow/compare/v0.1.1...v0.2.0
[0.1.1]: https://github.com/BMSaiko/kaizen-flow/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/BMSaiko/kaizen-flow/releases/tag/v0.1.0
