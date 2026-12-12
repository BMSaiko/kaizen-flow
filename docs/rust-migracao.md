# Migração Python → Rust: política de coexistência

Programa: migração gradual para o binário `kf` (Rust), por fronteira de processo (nunca PyO3/FFI, nunca branch longa). Os `.py` ficam como fallback até à decisão final.

## Features novas

**Regra: todo o código novo do kf é Rust.** Um `.py` novo em `core/scripts` não pode ficar `python`: o teste `test_rust_migracao.py` falha se um `python` não estiver em `core/scripts/python_legado.txt` (lista congelada; só muda com decisão do BMS).

1. **Folha pura** (0 `subprocess`, 0 terminal/WezTerm, só entrada → saída): escrever em Rust (`rust/`).
2. **Orquestração** (subprocess, painéis, terminal): portada só quando não depende de bibliotecas Python (`kf pr-watch`, `kf pr-fechar`, `kf hooks fire`, `kf release`, crate `kf-orq`); o resto também é Rust ([ADR 0014](adr/0014-tudo-para-rust.md)), com contrato escrito em `docs/contratos-orquestracao.md`: argv, stdout (JSON onde existir), rc e ficheiros tocados.
3. Em dúvida: é orquestração.

## Congelamento

- `em-migração` e `rust`: não editar o `.py` (a migração está a decorrer ou concluída). Corrigir no Rust.
- `rust`: o `sha256` da tabela é o do `.py` no momento da marcação; o teste `core/scripts/test_rust_migracao.py` falha se o ficheiro mudar. Sem `.py` (ou shim do dispatcher) o teste passa.

## O que o vault não liga

`core/scripts/python_portado.txt` lista os `.py` portados que ficam no core só como shim/fallback/paridade: `kf link` não os exige no `--check` nem os recria no `--apply` (o vault usa `kf <cmd>`). Cada leva de remoção do vault acrescenta as suas entradas; `test_rust_migracao.py` exige que existam em `core/scripts` e estejam `rust` na tabela.

## Mudar de estado

1. Editar a linha do script na tabela: `python` → `em-migração` → `rust`.
2. Ao marcar `rust`: `sha256sum core/scripts/<script>.py` e colar na coluna `sha256`.
3. Correr `python -m pytest core/scripts/test_rust_migracao.py -q`.
4. Script novo ou removido em `core/scripts/`: adicionar ou remover a linha (o teste exige cobertura nos dois sentidos).

## Estado por script

Formato: `| script | estado | sha256 | nota |`. Estados: `python`, `em-migração`, `rust`. `sha256` só para `rust`.

| script | estado | sha256 | nota |
|---|---|---|---|
| `auditar.py` | rust | 3ff83c9a3e3433ab432cef2a45e0b3f45f1f9e7f1045e6a1577a2a090ccadc56 | portado em `kf auditar` (crate `kf-quality`, paridade com golden congelado do Python: 23 casos com rc, stdout, relatório e estado do `ciclo`; os 20 casos de `test_auditar.py` cobertos; sintaxe Python via `rustpython-parser`; lookaround via `fancy-regex`); subcomandos `ciclo`, `checklist` e `added-lines` (consumido por `kf sp-cobertura-diff` e `test_kf_quality.py`); `.py` removido |
| `auto_commit.py` | rust | - | portado em `kf auto-commit` (crate `kf-git`: `auto_commit` com `Runner` injetável, `changed_under` e `system_runner_timed` com prazo de 120 s no push); `.py` removido |
| `avisos_caixa.py` | rust | ca6dc572a647735bf0b533258d36dc172942187c91a961bbf47fea4916e1b397 | portado em `kf-vault::cmd::avisos_hook` (`depositar`/`livre`/`recolher_em`); paridade: fixtures `bibliotecas/avisos/` (14 casos, golden só-Rust); `.py` removido (SP `kaizenflow-remover-py-bibliotecas-quentes-2026-12-10`) |
| `conftest.py` | python |  |  |
| `context-budget.py` | rust | 196174c5a363fbde02d8bf7d34d9b23fc786b8cc23b26a18c5088a24f332182b | portado em `kf context-budget` (`kf-core`, PR #233, paridade `test_kf_context_budget_parity.py`); `KF_RS=context-budget`; `.py` é shim `kf_shim` |
| `context-guard.py` | rust | 451b37e0eaa60ca1b3cc05a2d0f42a9ed1927894727ae0fe51d7517857c3217e | portado em `kf context-guard` (`kf-core::context_guard`, paridade 28 casos, ~40× mais rápido); `.py` removido, só `kf` |
| `da-stop.py` | rust | be5cc84634d7ddccb0d93062ae2b94ea902e9bfcb695c36c01bc5836ad28b014 | portado em `kf da-stop` (paridade 20 casos); `KF_RS=da-stop`; `.py` fica como fallback |
| `doc-list.py` | rust | - | portado em `kf doc-list` (crate `kf-doc`); sem `.py`, paridade só por golden congelado (20 casos, incl. cwd em subdiretório e isolação fora de repo); raiz por omissão = `kf_wt::root::repo_root` (`KF_ROOT`, git toplevel, marcador do repo) + `docsRoot` de `kaizen.config.json` (defeito `knowledge/projects`), `--root` tem precedência; fora de repo rc 2; `.py` removido |
| `doc-move.py` | rust | - | portado em `kf doc-move` (crate `kf-doc`); sem `.py`, paridade só por golden congelado (20 casos, incl. cwd em subdiretório e isolação fora de repo); mesma resolução de raiz que `doc-list`; `.py` removido |
| `doc_ops.py` | rust | - | portado em `kf-doc` (`kf doc-list`/`kf doc-move`) e `kf-vault::cmd::doc_ops` (`relocate`); sem importadores no repo nem no vault, `.py` removido (ADR 0013) |
| `dr-check.py` | rust | 8f20268766a2f5b1dcf21461d617f1f5d9b39c70db792c0b7d1a09268f16df06 | portado em `kf dr-check` (paridade 17 casos); `KF_RS=dr-check`; `.py` fica como fallback |
| `ds-export.py` | rust | 02d9ae2ff7f510b845381090a628d4990958fba92ec1940506f93ba0a36aa826 | portado em `kf ds-export` (crate `kf-ds`, paridade ≥18 casos com conteúdo dos ficheiros); `.py` removido |
| `ds-init.py` | rust | 05d41804827bd19ec92fe9c265e07ed0d83aac9cf803e001048d6761b6016127 | portado em `kf ds-init` (crate `kf-ds`, paridade ≥18 casos com conteúdo dos ficheiros); `.py` removido |
| `ds-lint.py` | rust | 1fc613478104f2b5609e5ebad1104015bec851077694a20f9b8837321dcca572 | portado em `kf ds-lint` (crate `kf-ds`, paridade ≥18 casos com conteúdo dos ficheiros); `.py` removido |
| `ds-validate.py` | rust | f16210a32e5bc95b90cf6630a45c9e7c0e852edc6aec7e7ceb679ce8aa0f9001 | portado em `kf ds-validate` (crate `kf-ds`, paridade ≥18 casos com conteúdo dos ficheiros); `.py` removido |
| `ds-verify.py` | rust | d23912b9875470dd5c7ac5840fe1abc1886bdee955f2ab8f6e4b844e110c7349 | portado em `kf ds-verify` (crate `kf-ds`, módulo `verify`: PNG decode/diff, config `design`, breakpoints, browser Node por subprocesso com driver embutido e seam `KF_DS_DRIVER`, lighthouse shell, relatório `json.dumps(indent=1)` via `pyfmt`); paridade: `test_kf_ds_verify_parity.py` (10 casos py↔kf com driver Node falso) + 7 testes cargo; a mensagem `screenshot ilegível` diverge do Python (erro de decode específico da implementação); `.py` mantido como fallback (`test_ds_gates.py`/`test_subprocess_roteado.py` continuam a testá-lo) — SP `kaizenflow-rust-ferramentas-2026-11-30` (ADR 0014) |
| `ds_core.py` | rust | ce1b9dcf8550bffe3691e28086125d6f18c73a17be280ddf9612680ce264dd7c | absorvido por `kf-ds` (`core.rs` tem `px`/`_valores` etc.; `verify.rs` consome-os); `.py` fica como fallback do `ds-verify` — SP `kaizenflow-rust-ferramentas-2026-11-30` (ADR 0014) |
| `handoff.py` | rust | - | portado em `kf handoff` (módulo `kf-vault::cmd::handoff`, envio ao painel em `handoff_pane.rs`); `.py` removido; ver `docs/handoff.md` |
| `handoff_pane.py` | rust | 7896110dc24c1012a8d8fdc5f0258c1e9a53c2c9492789044e90e07222b98974 | portado em `kf-vault::cmd::handoff_pane` (envio confirmado, `read_screen`, `pane_exists`, lock, lançamento detached; consumidores Rust: `handoff.rs`, `sp_handoff.rs`, `pane_launch.rs`); paridade: 20 testes cargo cobrem os 33 de `test_handoff_pane.py` (mapeamento por testes, não 1:1); `.py` mantido como fallback (importado por `handoff_spawn.py`, cujos consumidores estão fora do âmbito) — SP `kaizenflow-rust-paineis-handoff-2026-11-30` (ADR 0014), ver `docs/contratos-orquestracao.md` |
| `handoff_resume.py` | rust | - | portado em `kf handoff-resume` (módulo `kf-vault::cmd::handoff_resume`, retoma de loop em `loop_state::resume_order`); `.py` removido, o hook chama `kf handoff-resume`; ver `docs/handoff.md` e ADR 0012 |
| `handoff_spawn.py` | rust | 44ca537d139fece2637bc0dd78d97d2f368f633a49be73750d468e42ed92a3f7 | portado em `kf-vault::cmd::handoff_spawn` (`kf sp-handoff --spawn`); as primitivas de painel (`_spawn_pane`/`_wait_prompt`/`_send_line`) vivem em `kf-orq::pane_backend` + `handoff_pane::send_confirmed`; paridade: 20 testes cargo cobrem os 6 de `test_handoff_spawn.py`; `.py` mantido como fallback (o `scripts/pendentes.py` do vault ainda o importa) — SP `kaizenflow-rust-paineis-handoff-2026-11-30` (ADR 0014), ver `docs/contratos-orquestracao.md` |
| `herdr-spike-agent.py` | rust | a65fe65d0fb9fb96f4915717b52f399e81dbeda9c119b3a2344ac735a7756075 | portado em `kf herdr-spike-agent` (crate `kf-orq`, módulo `herdr_spike`: `plano`/`dry-run`/`correr` com backend injetável, `dumps_indent1` fiel ao `json.dumps(indent=1, ensure_ascii=False)` do `.py`; herdr e servidor por subprocesso); paridade: `test_kf_herdr_spike_parity.py` (dry-run py↔kf com e sem defeitos, uso rc 2) + 7 testes cargo; o fluxo real exige a CLI `herdr` (não verificado neste porte); `.py` mantido como fallback (`test_subprocess_roteado.py` continua a testá-lo) — SP `kaizenflow-rust-ferramentas-2026-11-30` |
| `kaizen_config.py` | rust | 4ed2708700709524c766d41cc01ab83b7062e54cc1ae016bb5903b3d4593c7d3 | portado em `kf config` (crate `kf-config`); paridade: fixtures `bibliotecas/config/` (golden só-Rust, 14 leitores via `kf config all`); o único importador Python (`painel_backend.py`) passou a chamar `kf config painel_backend|herdr` por subprocesso (sem binário → defeito `auto`/`None`); `.py` removido (SP `kaizenflow-remover-py-bibliotecas-quentes-2026-12-10`) |
| `kaizen_engine.py` | rust | - | portado em `kf engine` (crate `kf-engine`: `frontmatter`, `frontmatter-lines`, `campos`, `bloco`, `seccao`, `list`, `permitir`, `rewrite`, `autorizacoes`, `precisa`, `relocate`); `.py` removido (ADR 0013, autorização explícita do BMS 2026-12-08); contrato congelado em `test_kf_engine_golden.py` + `fixtures/golden-kf-engine/` (118 casos); latência mediana ~1,3 ms por chamada (100 chamadas, `rust/kf/tests/engine_latency.rs`, orçamento ≤5 ms); inclui a leitura do SP (`bloco`/`frontmatter`/`campos`/`seccao`/`ler`) do `sp_leitura.py` apagado; o carregador (`load`/`load_path`) vive em `kaizen_loader.py` |
| `kaizen_loader.py` | python |  | carregador dinâmico de `.py` irmãos (`load`/`load_path`), sem porta Rust possível; morava no `kaizen_engine`, que foi apagado (ADR 0013); partilhado pelo repo ligado e pelo vault (ADR 0009) |
| `kf-bench.py` | python |  | ferramenta de medição (p50/p95): Python por ser o instrumento que mede a migração, sai quando a migração acabar ([ADR 0014](adr/0014-tudo-para-rust.md) §4) |
| `kf_errlog.py` | rust | fdf5034cfd104e25535da959c4dd0b1593bfe647b01963e84c2d09802ee90f55 | portado em `kf-sp::kf_errlog` (`filter_args`, `register`/`register_at`); paridade: fixtures `bibliotecas/errlog/` (golden só-Rust) + `rust/kf-sp/tests/errlog_cruzado.rs` (só-Rust); o `clean_text` Rust é um superset propositado do Python (aplica também `kf_core::secret_scan::redact`: github_pat_, bearer, AIza…, xoxs/xoxr) para não perder redacção dos consumidores Rust (`sp_estado`/`sp_journal`/`sp_preflight`/`sp_resume`); `.py` removido (SP `kaizenflow-remover-py-bibliotecas-quentes-2026-12-10`) |
| `kf_erros.py` | rust | d832145bf5180e1ee345cd313398e86306e2b165f169a13dda57f8a8619b3cef | portado em `kf-sp::kf_erros`; paridade: fixtures `bibliotecas/erros/` (14 casos, golden só-Rust) + `fixtures_iguais_ao_esperado`; `.py` removido (SP `kaizenflow-remover-py-bibliotecas-quentes-2026-12-10`) |
| `kf_guard.py` | rust | 81b36e4c14f454beb1da5892e3197ae93a92325a3c09265429b5f67e896e0545 | portado em `kf guard` (crate `kf-guard`, hook stdin + `diff`; paridade 42 casos de hook e 6 de diff: rc, stderr, log; `gh` falso no PATH); `.py` removido, só `kf` (adapter PreToolUse chama `kf guard` direto, sem shim nem fallback) |
| `kf_nomes.py` | rust | 1dfa2f5ebdcfe0d5ef170ca9ac22a90799065f8f4caf62b1b7ba1476c53049b4 | portado em `kf-sp::pane_names` (SP `kaizenflow-rust-paineis-handoff-2026-11-30`, ADR 0014); paridade: 9 testes cargo cobrem os 24 do `test_kf_nomes.py` (nomes/colisões, registo/resolução/remoção, `kaizen` reservado, poda, ficheiro corrompido, `detect_main`, escrita atómica, ref morta, idempotência); sem importadores `.py` restantes; `.py` e teste removidos após CI verde do PR 399 (2026-12-11) |
| `kf_quality.py` | rust | 340434f3d5576006f63d3a08c75a4427bb6be977eef09f854d9005041185f4bc | portado em `kf quality` (crate `kf-quality`, módulo `quality`: 7 etapas por ordem, runner injetável, base por `origin/<ramo_principal>` ou `--base`, ferramentas por subprocesso como o `run_visivel` do `.py`; a etapa `protegidos` chama `kf ship-testes-guard`); paridade: `test_kf_quality_parity.py` (6 casos py↔kf) + os 12 de `test_kf_quality.py`; `.py` mantido como fallback — SP `kaizenflow-rust-ferramentas-2026-11-30` |
| `kf_rust_latencia.py` | python |  | ferramenta de medição (py vs kf): Python por ser o instrumento que mede a migração ([ADR 0014](adr/0014-tudo-para-rust.md) §4) |
| `kf_ship_testes_guard.py` | rust | 20c1f85022eca89c67d3f27a4d5f7414f1e96dbc725b5b9254e439c56a8527e2 | portado em `kf ship-testes-guard` (crate `kf-quality`, módulo `ship_testes_guard`: merge-base/diff/ls-tree/show por subprocess, `verificar` e `ler_aposentados` puros, mesmos rc 0/1/3/4/64); paridade: `test_kf_quality_parity.py` (guard py↔kf) + os 11 de `test_kf_ship_testes_guard.py`; `.py` mantido como fallback — SP `kaizenflow-rust-ferramentas-2026-11-30` |
| `loop_estado.py` | rust | c709788cae98fde5a4864a59435dbe4ff6e766fbf4033cac253be5a606637735 | portado em `kf loop-state` (módulo `kf-vault::loop_state` + `cmd/loop_state.rs`); paridade: 9 testes cargo cobrem os 17 do `test_loop_estado.py` (formas de `parse_fim`, «até às», fuso/DST/mudança de dia com `--tz`, set/get/clear, corrompido/expirado, filtro por dono, teto de tentativas, lock por repo, log, bloco de handoff e ordem de retoma); sem importadores `.py` restantes; `.py` e teste removidos após CI verde do PR 399 (2026-12-11) |
| `modelos.py` | rust | 72b7766568fc1ad68d49393b7d353b5f6e40d8f59592bd9bcdbf038b1efd6b65 | portado em `kf-modelos` + CLI `kf modelos` (list/get/michi/args/resolve-model/set/sync/local, saída idêntica ao `.py`; envelope JSON v1 via stdin para delegates); paridade: fixtures `bibliotecas/modelos/` (golden só-Rust); sem `--config`, `kf modelos` usa a raiz do vault (`vault_root()`, convenção dos outros `kf`; um binário não tem o ancoradouro `__file__` do `.py`, cujo default é `core/.claude/modelos.json` com conteúdo idêntico); `cli_args` continua a delegar (`KF_RS=modelos`); `.py` removido (SP `kaizenflow-remover-py-bibliotecas-quentes-2026-12-10`) |
| `open-doc.py` | rust | 754df13bd9f9f1105f50b50884724c9a6ac7c8e7ad8a2be14d8f5a07216ac56f | portado em `kf open-doc` (crate `kf-core`; raiz por `--root` ou `repo_root()`, defeito do `.py` é o pai do diretório do script); paridade: `test_kf_open_doc_parity.py` (árvore real e `--limit`) + os 2 casos de `test_open_doc.py` cobertos em cargo; `.py` mantido como fallback até o seletor WezTerm (`term init` instala-o) chamar `kf` — SP `kaizenflow-rust-ferramentas-2026-11-30` |
| `painel_backend.py` | rust | 2ff1fd9f464ee88caff7bc72dcf658818b1c0a815bb44eb1060209440f88f782 | portado em `kf-orq::pane_backend` (trait `Backend` + Wezterm/Tmux/Herdr/Background, runner injetável, `by_name`/`choose`/`missing`/`current_pane`) e `kf pane` (`pane_cli`); paridade: 22 testes cargo cobrem os 42 de `test_painel_backend.py` (mapeamento por testes, não 1:1); `Herdr::send` fica com o defeito do trait (False) — o envio confirmado de herdr vive em `handoff_pane::send_confirmed`, igual ao Python que roteia herdr por `_send_line`; `.py` mantido como fallback até os consumidores Python fora do âmbito serem portados (ds-verify, herdr-spike-agent, kf-bench, kf_errlog, kf_ponte, kf_quality, kf_rust_latencia, kf_ship_testes_guard, parity, test_sp_validate_hook, test_subprocess_roteado) — SP `kaizenflow-rust-paineis-handoff-2026-11-30` (ADR 0014), ver `docs/contratos-orquestracao.md` |
| `parity.py` | python |  | fica Python: harness de paridade (~20 testes) e instrumento da migração; sai no python-zero; desvio ao passo 4 do SP `kaizenflow-rust-ferramentas-2026-11-30` justificado |
| `kf_bin.py` | python |  | fica Python: helper `_kf_bin` extraído de `test_parity.py` (aposentado na fase 6 do SP `kaizenflow-nativo-testes-2026-11-29`) para os testes de paridade restantes; lógica equivalente já portada para `kf-parity`; sai no python-zero |
| `plan-validate.py` | rust | 016e54b3f9ed4c57f935e653d36b4b2dd03d7f4b3c4afafafc12c090bce8f78e | portado em `kf plan-validate` (paridade 27 casos); `KF_RS=plan-validate`; `.py` fica como fallback |
| `pr_fechar.py` | rust | 0c7e7dde0c3a6efd68d9bbf907faa1e996949d76375932fcf89b0e2b3ea50382 | portado em `kf pr-fechar` (crate `kf-orq`; gates do perfil e `bloqueado`; gates do perfil e `bloqueado` nativos; testes portados para `cargo` (19) e `core/scripts/test_pr_fechar_cli.py`; `.py` removido |
| `quality-ratchet.py` | rust | 7932a6bc4783f7dbceeeb4ccf421412bc317893322f94a951ddb4289301e2181 | portado em `kf quality-ratchet` (crate `kf-quality`, paridade 25 casos com ruff real); ruff/mypy/eslint/tsc/git por subprocess (`KF_PYTHON` escolhe o Python); `.py` removido |
| `skill-cut.py` | rust | 4c44198aaa82f3da1500458c66470e1408de1e9102453776a896b293c2fecbc5 | portado em `kf skill-cut` (módulo `kf-doc::skill_cut`, paridade 21 casos congelados com conteúdo dos ficheiros); `.py` removido |
| `sp-aprovar.py` | rust | 4548d5c072c5faf500a2d31fa74f100fc6b41fe6ea8167f9d449eb3c93bb120b | portado em `kf sp-aprovar` (módulo `kf-sp::sp_aprovar`; testes em `rust/kf/tests/sp_aprovar_execucao.rs`); `.py` removido |
| `sp-autor.py` | rust | 33d0f8991f3ed3598fa4e2f05bb14c3d9742214ff72817001064d78be214724f | portado em `kf sp-autor` (crate `kf-vault::cmd::sp_autor`; backend injetável via `Ctx.backend`/`Ctx.io`; `--fechar` sem backend usa `Nulo` = parity com o `None` do py; testes `rust/kf-vault/tests/sp_autor.rs` 40 casos; paridade 10 fixtures py↔Rust provada no porto; golden sobrevivente só-do-`kf` em `test_kf_sp_autor_parity.py` (fixtures `parity-sp-autor/`)); `.py` removido |
| `sp-cobertura-diff.py` | rust | 9452f9d59e97181f93f3d73d1748dd40edbd1ad8f9cef548ff3bad5448765a26 | portado em `kf sp-cobertura-diff` (crate `kf-sp`; parsers lcov/JSON/Cobertura-XML por regex, `added_lines` via `kf-quality`, limiar via `kf-config`; paridade 13 casos rc+stdout com repo git real provada no porto; golden sobrevivente só-do-`kf` em `test_kf_sp_cobertura_parity.py`); `kf_errlog::wrap` como os restantes CLIs do ciclo); `.py` removido |
| `sp-envelhecer.py` | rust | - | portado em `kf sp-envelhecer` (crate `kf-sp`, módulo `sp_envelhecer`: `plan`, `aplicar_texto`, selo diário do `--hook` e commit automático por `kf_git::auto_commit`); `.py` removido |
| `sp-escalao.py` | rust | 63100a961f631bedae6dab728927959245198a059f7228ba04fee9841147cab4 | portado em `kf sp-escalao` (paridade 28 casos, mini-argparse `kf-sp::pyargs`); `KF_RS=sp-escalao`; `.py` fica como fallback |
| `sp-estado.py` | rust | 0341b8bd6e360fb7e29206af78f7c1ef9082e185eb2fe82a7c93a1d658662255 | portado em `kf sp-estado` (módulo `kf-sp::sp_estado`; 24 goldens CLI em `fixtures/parity-sp-estado` e vista; usa `estado_base`, `painel_estado`, `estado_migracao`, `kf_errlog`); `.py` removido |
| `sp-execucao.py` | rust | ee89d2a644a3c9bc3699cd6e9aba3b55828eae59da55209e5083e079c81e98a7 | portado em `kf sp-execucao` (módulo `kf-sp::sp_execucao`); `.py` removido |
| `sp-handoff.py` | rust | - | portado em `kf sp-handoff` (módulo `kf-vault::cmd::sp_handoff`, `--spawn` em `handoff_spawn.rs`); `.py` removido |
| `sp-list.py` | rust | - | portado em `kf sp-list` (crate `kf-sp`, módulo `sp_list`); sem `.py`, paridade só por golden congelado (`parity-sp-list`, 18 casos, incl. 017-sem-root-marcador e 018-cwd-subdir); raiz por omissão = `kf_wt::root::repo_root` (`KF_ROOT`, git toplevel, marcador do repo) + `spRoot` de `kaizen.config.json`, `--root` tem precedência; fora de repo rc 2; `.py` removido |
| `sp-metricas.py` | rust | edc9529ce21fdd88c3fc147e388b60fea794ec778d53d469720fa9b5f82f4c5a | portado em `kf sp-metricas` (crate `kf-sp`; `registar` e `--reflect`; custo sempre vazio sem `claude-usage.py`; paridade 9 fixtures py↔Rust provada no porto; golden sobrevivente só-do-`kf` em `test_kf_metricas_parity.py` (fixtures `parity-metricas/`)); `kf_errlog::wrap` como os restantes CLIs do ciclo); `.py` removido |
| `sp-move.py` | rust | 0f615bdb8ca95f060168b2e3af5c56fa5689b53b3c5557eab9d678fdd217db7b | portado em `kf sp-move` (módulo `kf-orq::sp_move`; claim de agente, hooks `sp.moved`, `--next`, `--start`, `--tipo dr\|dp` e raiz pelo git toplevel do cwd; testes de integração e e2e com worktrees); `sp-metricas` agora chamado via `kf sp-metricas`; `.py` removido |
| `sp-preflight.py` | rust | 417c4cceede7b61e6a54fc6350df7527da3fea32210f952a0fb13af1b9a01665 | portado em `kf sp-preflight` (módulo `kf-sp::sp_preflight`; 31 testes cargo com repos git reais e 18 casos CLI em `core/scripts/test_sp_resume_cli.py`); `.py` removido |
| `sp-report.py` | rust | b2bf8ca4f888bd0850b6fdfcc61d3ec3469874d85ca62ef834a7dfdc70cc9356 | portado em `kf sp-report` (módulo `kf-sp::sp_report`; golden da saída; raiz pelo git toplevel do cwd); `.py` removido |
| `sp-resume.py` | rust | c6da891b56e3290b8e5e2d98792eac106c37a0a90ee60659ea64852c060dd462 | portado em `kf sp-resume` (módulo `kf-sp::sp_resume`; 34 testes cargo; pausa por quota/rede lê `kf-sp::painel_estado`, pré-voo via `sp_preflight`, lock via `kf-disco`); `.py` removido |
| `sp-revisor.py` | rust | 509c160b9b1abd817915645d4b5ea074451eba1d3849a5edd713e599b567823d | portado em `kf sp-revisor` (módulo `kf-vault::cmd::sp_revisor`; golden congelado do Python em 21 testes cargo: `--dry-run`, `--inline`, rc 0/1/2/3 do `--esperar`; só leitura, modelo ≠ executor); `.py` removido |
| `sp_aprovacao.py` | rust | 7b8ab9a8b388fea1c64835e044a01d7e811c519f4e54d5d9d5380c62c0ec200a | portado em `kf-sp::sp_aprovacao` (`pending`/`eight_sections`/`write_fields`); paridade: fixtures `bibliotecas/aprovacao/` (14 casos) contra Rust em `rust/kf-sp/tests/aprovacao_cruzado.rs` (CRLF preservado); `.py` removido |
| `sp_disco.py` | rust | 3ee5f59e9bb47a91933c1416c399c3a9dfba9dfeff2aedfbb27511ed269db0ad | portado no crate `kf-disco` (bloqueio/guardar/ler_json/locks/heartbeat); paridade: fixtures `bibliotecas/disco/` (5 casos) contra Rust em `rust/kf-disco/src/lib.rs` (lock/estado byte a byte); `.py` removido |
| `sp_estado_base.py` | rust | 411a583f10f2b3678a831d925015649a18ef5708145844864086bbf63e299308 | portado em `kf-sp::estado_base`; paridade: fixtures `bibliotecas/estado-base/` (6 casos) contra Rust em `rust/kf-sp/tests/estado_cruzado.rs`; `.py` removido |
| `sp_estado_migracao.py` | rust | 7a3d72323e606f33b879aeadf85de52dfffc54a7b3dd04102348374a8b6886b8 | portado em `kf-sp::estado_migracao::migrate_old`; paridade: fixtures `bibliotecas/estado-migracao/` (9 casos) contra Rust em `rust/kf-sp/tests/estado_cruzado.rs`; `.py` removido |
| `sp_journal.py` | rust | ecd0a962c27e3e1e3e01140cc0137296ed5846e7f8328c4579a0fab97a1154b9 | portado em `kf sp-journal` (módulo `kf-sp::sp_journal`; 35 testes cargo, paridade byte a byte de checkpoint, journal e `estado` com o Python; `hold` e `journal_signals` cobrem SIGINT/SIGTERM/SIGHUP e o fecho da consola Windows); `.py` removido |
| `sp_painel_estado.py` | rust | 0e091c024e41c0d695d3f0b54bbfdaaed5ef960bcd137cbb24a7b18bb1f860b4 | portado em `kf-sp::painel_estado` (17 pub fn); paridade: fixtures `bibliotecas/painel-estado/` (13 casos) contra Rust em `rust/kf-sp/tests/estado_cruzado.rs` (transições, teto `MAX_PARALELO`, `SemVaga`, nomes/slug inválidos, migração); `.py` removido |
| `sp_progresso.py` | rust | 1582fa27a421f2de3e48a698929d29485293373724f1149fdb9aed2645e3f16d | portado em `kf-orq::sp_progresso` (10 testes + EC-037 UTF-8); `.py` removido |
| `wez.py` | rust | 2bbf6a7d23d1820389db9d4413179a62951e906c38fab67e2c2e84bc8daebc1b | portado em `kf wez` (módulo `kf-vault::cmd::wez`; runner `Sys` injetável; golden congelado do Python em 94 casos cargo: pane, send, read, layout, cfg; os 63 testes de `test_wez.py` cobertos); `.py` removido; layouts em `core/scripts/wez-layouts/` |

## Testes Python → Rust

Mapa dos `core/scripts/test_*.py` (SP `kaizenflow-nativo-testes-2026-11-29`). Lista, não tabela: o parser de `test_rust_migracao.py` lê tabelas como `script | estado | sha256 | nota` (mesma razão da secção «Fora de core/scripts»). Estados:

- `coberto`: o módulo tem testes cargo com cobertura ≥; os casos py podem aposentar na fase 4/6 (guarda `testes_aposentados.txt` fixa o mínimo de asserts).
- `golden-kf`: golden só-do-`kf` (fixtures `parity-*` congelados); os casos CLI vivem só no `.py` → portar para cargo na fase 4 (runner golden em `kf-parity`: `run_golden`/`run_golden_conteudo`).
- `paridade`: paridade py↔kf com os dois lados a correr (instrumento da migração, como `parity.py`); fica até ao python-zero.
- `fallback`: testa um `.py` que se mantém como fallback (estado `python` ou `rust` com `.py` retido na tabela acima); fica até ao python-zero.
- `portado`: já portado para cargo neste SP; o `.py` aposenta com CI verde (fase 6).

- `test_ds_gates.py` (7 casos) — fallback: `ds-verify.py`/`ds_core.py` retidos como fallback (tabela acima).
- `test_ds.py` (3) — fallback: `ds_core.py` fallback (contraste WCAG).
- `test_handoff_pane.py` (38) — coberto: `kf-vault::cmd::handoff_pane`, 20 testes cargo cobrem 33 (nota da tabela); `.py` fallback retido.
- `test_handoff_spawn.py` (6) — coberto: `kf-vault::cmd::handoff_spawn`, 20 testes cargo cobrem 6 (nota da tabela).
- `test_herdr_spike_agent.py` (2) — fallback: `herdr-spike-agent.py` fallback.
- `test_kaizen_loader.py` (14) — fallback: `kaizen_loader.py` é `python` (sem porta Rust possível).
- `test_kf_amata_golden.py` (2) — portado: `rust/kf/tests/golden_amata.rs` (4 testes >= 2 py; goldens amata-sessao/amata-cas-lint); `.py` aposenta com CI verde.
- `test_kf_bench.py` (4) — fallback: `kf-bench.py` é `python` (instrumento de medição).
- `test_kf_bin_fresco.py` (10) — fallback: testa `_kf_bin()` do `parity.py` (harness fica até ao python-zero).
- `test_kf_context_budget_parity.py` (2) — portado: runner golden em `kf-parity` + `rust/kf/tests/golden_context_budget.rs` (7 fixtures); `.py` aposenta com CI verde.
- `test_kf_context_guard_parity.py` (2) — portado: `rust/kf/tests/golden_context_guard.rs` (2 testes >= 2 py; golden parity-context-guard); `.py` aposenta com CI verde.
- `test_kf_da_stop_parity.py` (2) — portado: `rust/kf/tests/golden_da_stop.rs` (2 testes >= 2 py; golden parity-da-stop); `.py` aposenta com CI verde.
- `test_kf_doc_parity.py` (3) — portado: `rust/kf/tests/golden_doc.rs` (5 testes >= 3 py; goldens doc-list/doc-move + fora-de-repo isola); `.py` aposenta com CI verde.
- `test_kf_ds_parity.py` (2) — portado: `rust/kf/tests/golden_ds.rs` (8 testes >= 8 py; goldens ds-{validate,lint,export,init} com conteudo); `.py` aposenta com CI verde.
- `test_kf_ds_verify_parity.py` (10) — paridade: py↔kf com driver Node falso; `ds-verify.py` fallback retido.
- `test_kf_engine_golden.py` (5) — portado: `rust/kf/tests/golden_engine.rs` (23 testes >= 23 py; matriz 118 goldens engine); `.py` aposenta com CI verde.
- `test_kf_herdr_spike_parity.py` (3) — paridade: dry-run py↔kf; `herdr-spike-agent.py` fallback retido.
- `test_kf_metricas_parity.py` (2) — portado: `rust/kf/tests/golden_metricas.rs` (2 testes >= 2 py; golden parity-metricas, errlog fora do caso); `.py` aposenta com CI verde.
- `test_kf_open_doc_parity.py` (2) — paridade: py↔kf; `open-doc.py` fallback retido.
- `test_kf_painel_parity.py` (2) — portado: `rust/kf/tests/golden_painel_hook.rs` (2 testes >= 2 py; golden parity-kf-painel-hook com conteudo); `.py` aposenta com CI verde.
- `test_kf_quality_parity.py` (6) — paridade: py↔kf; `kf_quality.py` fallback retido.
- `test_kf_quality.py` (12) — fallback: `kf_quality.py` fallback (12 casos registados na tabela).
- `test_kf_quality_ratchet_parity.py` (2) — portado: `rust/kf/tests/golden_quality_ratchet.rs` (2 testes >= 2 py; golden parity-quality-ratchet, KF_PYTHON); `.py` aposenta com CI verde.
- `test_kf_rust_latencia.py` (6) — fallback: `kf_rust_latencia.py` é `python` (instrumento).
- `test_kf_segunda_vaga_parity.py` (2) — portado: `rust/kf/tests/golden_segunda_vaga.rs` (6 testes >= 6 py; goldens dr-check/sp-escalao/plan-validate); `.py` aposenta com CI verde.
- `test_kf_ship_testes_guard.py` (11) — fallback: `kf_ship_testes_guard.py` fallback (11 casos registados na tabela).
- `test_kf_skill_cut_parity.py` (2) — portado: `rust/kf/tests/golden_skill_cut.rs` (2 testes >= 2 py; golden parity-skill-cut com conteudo); `.py` aposenta com CI verde.
- `test_kf_sp_autor_parity.py` (2) — portado: `rust/kf/tests/golden_sp_autor.rs` (2 testes >= 2 py; golden parity-sp-autor); `.py` aposenta com CI verde.
- `test_kf_sp_cobertura_parity.py` (1) — portado: `rust/kf/tests/golden_sp_cobertura.rs` (14 testes >= 14 py; sp-cobertura-diff com repo git real); `.py` aposenta com CI verde.
- `test_kf_sp_list_parity.py` (3) — portado: `rust/kf/tests/golden_sp_list_fixtures.rs` (3 testes >= 3 py; goldens parity-sp-list incl. 017/018 + cwd subdir); `.py` aposenta com CI verde.
- `test_kf_sp_move.py` (4) — coberto: `kf-orq::sp_move` (17+1 testes) + `kf/tests/sp_move_agent.rs`; casos py aposentam com a guarda.
- `test_kf_version.py` (2) — coberto: `kf/tests/version.rs` (3 testes).
- `test_open_doc.py` (2) — coberto: `kf-core::open_doc` (2 testes; nota da tabela: «cobertos em cargo»).
- `test_painel_backend.py` (69) — coberto: `kf-orq::pane_backend` (22 testes cobrem 42, nota da tabela); `.py` fallback retido.
- `test_parity.py` (22) — portado: `kf-parity` 20 testes + 4 `base_isolada` em `kf-test::env_guard` + entrypoint em `kf/tests/parity_entrypoint.rs` (25 ≥ 22); harness alignado com o `.py` (KF_RS=0 no lado py, fallback newline, diff unificado no golden touched, `--golden` no CLI).
- `test_pr_fechar_cli.py` (2) — coberto: `kf-pr` (19 testes cargo, nota da tabela); casos py aposentam com a guarda.
- `test_rust_migracao.py` (10) — portado: `kf-quality::rust_migracao` (12 unit + 5 integração, 17 casos ≥ 10 py, mensagens 1:1); `.py` fica (gate 3 do SP).
- `test_sp_estado_cli.py` (2) — coberto: `kf-sp::sp_estado` (24 goldens, nota da tabela).
- `test_sp_resume_cli.py` (18) — coberto: `sp-preflight` (31 testes cargo, nota da tabela).
- `test_sp_validate_hook.py` (7) — coberto: `kf-sp::sp_validate` (`sp_validate_casos.rs` + fixtures `parity-sp-validate`).
- `test_subprocess_roteado.py` (4) — fallback: roteamento de `.py` fallback (`ds-verify`, `herdr-spike-agent`).

Contagens: 42 ficheiros, 4199 linhas, ~380 casos. Sem órfãos: os 14 `golden-kf` portados na fase 4 (77 testes novos em `rust/kf/tests/golden_*.rs`). Portados: `test_kf_context_budget_parity.py` (fase 1), `test_rust_migracao.py` (fase 2), `test_parity.py` (fase 3) + os 14 golden-kf (fase 4). Aposentados com CI verde (fase 6): os 14 golden-kf + `test_kf_context_budget_parity.py` + `test_parity.py` (16 ficheiros, entradas em `testes_aposentados.txt`); restam 26 `test_*.py` em `core/scripts`. Fica até ao python-zero: 11 `fallback` + 4 `paridade` + `test_kf_bin_fresco.py`.

## Fora de core/scripts

SP `kaizenflow-rust-fora-de-scripts-2026-11-30`: os `.py` fora de `core/scripts` (gate python-zero) com decisão por ficheiro (lista, não tabela: o parser de `test_rust_migracao.py` lê tabelas como `script | estado | sha256 | nota`).

- `catalog/kf_catalogo.py` + `tests/test_kf_catalogo.py` — **porta**: `kf-catalog` (`kf catalog`), PR #384/#381; removidos antes deste SP.
- `usage/kaizen_usage.py` — **porta**: crate `kf-usage` (`kf usage|report`); paridade py↔kf byte a byte (28 casos: stdout/rc/stderr, warnings, `n/a`, rc 2); `.py` removido após CI verde.
- `usage/prices.json` — **movido**: embutido no crate via `include_str!` (`rust/kf-usage/prices.json`); `--prices` e a config `prices` mantêm-se.
- `tests/test_usage.py` + `tests/test_usage_hardening.py` — **portados**: `rust/kf-usage/tests/{usage,hardening}.rs` (26 testes cargo); removidos.
- `docs/assets/build-diagrams.py` — **removido**: assets SVG versionados e o CI não os regenera; `CONTRIBUTING.md` passa a indicar edição direta dos SVG.
- `tests/test_orfaos.py` — **portado**: `rust/kf-quality/tests/orfaos.rs` (candidatos, ficheiros, regex de chamador, isenção `OBSOLETO`); removido.

Divergências aceites do `kaizen_usage.py`: textos de erro do argparse vs as mensagens do Rust (rc e prefixos iguais); formatos de timestamp exóticos que o `fromisoformat` aceita e o parser Rust não; ordenação de ficheiros glob — Python é arbitrária (ordem do `scandir`) e o Rust ordena por nome, pelo que empates de timestamp podem trocar linhas de tabelas empatadas.

## Divergências conhecidas

- `sp-autor --avisar`: se o `send` do backend falhar com exceção, o `.py` propagava e o `main` imprimia «aviso falhou (ignorado)» em stderr; o Rust (`kf-vault::cmd::sp_autor`) trata o erro como send-falso e deposita na caixa (`aviso: caixa`) — comportamento novo defensável, sem exceção.
- `sp-autor --max-espera`: valores negativos são rejeitados com rc 2 (o argparse do `.py` aceitava-os); abreviaturas de opção do argparse (ex.: `--max`) não são aceites — exige-se o nome completo (ao contrário de `sp-cobertura-diff`, que as aceita).

## Decisão final da orquestração

`wez` passou a `kf wez` ([ADR 0002](adr/0002-wez.md)). As famílias `painel_backend`, `herdr_*` e o resto de `handoff*` (`handoff_pane`, `handoff_spawn` reduzido às primitivas de painel) passaram a Rust — SP `kaizenflow-rust-paineis-handoff-2026-11-30` ([ADR 0014](adr/0014-tudo-para-rust.md)); os `.py` ficam como fallback até os consumidores Python fora do âmbito serem portados; `handoff_resume.py` passou a `kf handoff-resume` e foi removido (ADR 0012); `handoff.py` e `sp-handoff.py` passaram a `kf handoff` e `kf sp-handoff`, o que deixa o [ADR 0005](adr/0005-handoff.md) ultrapassado nessa fronteira; `kf_term_*` e `michi_handoff_auto` passaram a `kf term`/`kf michi-handoff-auto` (ADR 0011) (ADRs em `docs/adr/0001`-`0007`). `sp_vigia` e `kf_factory` saíram da tabela: removidos ([ADR 0010](adr/0010-remover-factory-orquestracao.md)). Medições e % migrada: [`rust-migracao-relatorio.md`](rust-migracao-relatorio.md).

## Remoção de `kf_rust_metricas` (2026-12-12)

SP `kaizenflow-nativo-python-zero-2026-11-29` (walking skeleton): `kf_rust_metricas.py` e `test_kf_rust_metricas.py` apagados — instrumento de medição da migração ([ADR 0014](adr/0014-tudo-para-rust.md) §4), sai no python-zero; sem porta Rust. Linha da tabela e entrada do mapa removidas; `python_legado.txt`/`strict_modules.txt` perdem a linha; `testes_aposentados.txt` ganha a entrada.

## Remoção do `kf_ponte` (2026-12-12)

SP `kaizenflow-rust-ferramentas-2026-11-30`: `kf_ponte.py` e `test_kf_ponte.py` apagados. Consumidores só os dois testes CLI (`test_pr_fechar_cli.py`, `test_sp_resume_cli.py`), repontados para `test_parity._kf_bin`; a ponte JSON v1 morre no python-zero. Linha removida da tabela (padrão da remoção do `kf_shim`).

## Remoção do `kf_shim` (2026-12-05)

SP `kaizenflow-port-rust-kf-shim-remocao-2026-12-04`: `kf_shim.py` e `test_kf_shim.py` apagados. Os scripts só-delegação foram removidos com os seus testes (golden em `parity`), os callers (hooks, adapters, skills, dispatcher) chamam `kf` diretamente e sem `kf` falham com erro explícito, sem recuo para Python. `sp-list.py` mantém Python só para argv que o `kf` não cobre.

## Decisão final das bibliotecas

A exceção de caminho quente dos ADR 0008/0009 está **revogada** ([ADR 0014](adr/0014-tudo-para-rust.md), 2026-12-10): com os consumidores em Rust (hooks chamam `kf` direto, `kaizen_engine` apagado, ciclo de SPs em Rust) já não há importador Python em ciclo. As bibliotecas `kaizen_config`, `modelos`, `kf_errlog`, `kf_erros` e `avisos_caixa` foram portadas com paridade provada e marcadas `rust` — SP `kaizenflow-rust-libs-quentes-2026-11-30` (fixtures `bibliotecas/<lib>/`, agora golden só-Rust; os ficheiros cruzados py↔Rust foram convertidos para só-Rust); os 5 `.py` e os testes dedicados foram removidos — SP `kaizenflow-remover-py-bibliotecas-quentes-2026-12-10` (o único importador Python, `painel_backend.py`, passou a `kf config` por subprocesso); as do ciclo de SPs (`sp_disco`, `sp_estado_base`, `sp_painel_estado`) — SP `kaizenflow-rust-ciclo-sp-2026-11-30`. A paridade que existia era só na fronteira CLI (`kf config|modelos|disco --json`), não na API dos módulos.

Exercício da autorização do BMS de 2026-12-08 («o mais completo e correto, full rust no py», registada no [ADR 0013](adr/0013-motor-python-removido.md)): o `kaizen_engine.py` saiu de Python e foi apagado — a sua API já tinha porta completa em `kf engine` e o contrato ficou congelado nos golden `test_kf_engine_golden.py`; só o carregador dinâmico (`kaizen_loader.py`) ficou Python por natureza, sem porta Rust possível.

## Binário `kf` fresco nos testes de paridade

`test_parity._kf_bin()`: se já há binário (`release`, senão `debug`), corre `cargo build` desse perfil uma vez por sessão (incremental: no-op se fresco, recompila se mudou algum `.rs`/`Cargo.*`), por isso não há módulo Python a migrar. Sem `cargo` ou com build falhado, falha com a instrução. `KF_BIN` explícito é respeitado sem recompilar. Sem binário: skip, como antes (CI sem Rust não compila).
