# Migração Python → Rust: política de coexistência

Programa: migração gradual para o binário `kf` (Rust), por fronteira de processo (nunca PyO3/FFI, nunca branch longa). Os `.py` ficam como fallback até à decisão final.

## Features novas

**Regra: todo o código novo do kf é Rust.** Um `.py` novo em `core/scripts` não pode ficar `python`: o teste `test_rust_migracao.py` falha se um `python` não estiver em `core/scripts/python_legado.txt` (lista congelada; só muda com decisão do BMS).

1. **Folha pura** (0 `subprocess`, 0 terminal/WezTerm, só entrada → saída): escrever em Rust (`rust/`).
2. **Orquestração** (subprocess, painéis, terminal): portada só quando não depende de bibliotecas Python (`kf pr-watch`, `kf pr-fechar`, `kf hooks fire`, `kf release`, crate `kf-orq`); o resto fica em Python, com contrato escrito em `docs/contratos-orquestracao.md`: argv, stdout (JSON onde existir), rc e ficheiros tocados.
3. Em dúvida: é orquestração.

## Congelamento

- `em-migração` e `rust`: não editar o `.py` (a migração está a decorrer ou concluída). Corrigir no Rust.
- `rust`: o `sha256` da tabela é o do `.py` no momento da marcação; o teste `core/scripts/test_rust_migracao.py` falha se o ficheiro mudar. Sem `.py` (ou shim do dispatcher) o teste passa.

## Mudar de estado

1. Editar a linha do script na tabela: `python` → `em-migração` → `rust`.
2. Ao marcar `rust`: `sha256sum core/scripts/<script>.py` e colar na coluna `sha256`.
3. Correr `python -m pytest core/scripts/test_rust_migracao.py -q`.
4. Script novo ou removido em `core/scripts/`: adicionar ou remover a linha (o teste exige cobertura nos dois sentidos).

## Estado por script

Formato: `| script | estado | sha256 | nota |`. Estados: `python`, `em-migração`, `rust`. `sha256` só para `rust`.

| script | estado | sha256 | nota |
|---|---|---|---|
| `auditar.py` | python |  | fica `python`: valida sintaxe Python com `ast.parse` (sem equivalente em Rust sem dependência de parser), 8 chamadas `git` e lança `sp-new`; não está em caminho quente; vai para a lista de orquestração |
| `auto_commit.py` | python |  |  |
| `avisos_caixa.py` | python |  | biblioteca: fica em Python (ADR 0008); sem CLI, importada por sp-autor, avisos-hook e sp-fila (caminho quente, sem fronteira de processo); sem `KF_RS` |
| `conftest.py` | python |  |  |
| `context-budget.py` | rust | aca94551beae6eb6d4f12de6b86e72fee6f697137a9641bbb9dd5f210cb21565 | portado em `kf context-budget` (`kf-core`, PR #233, paridade `test_kf_context_budget_parity.py`); `KF_RS=context-budget`; `.py` é shim `kf_shim` |
| `context-guard.py` | rust | 4d71e6a8c2e9c3ccdf73752f04bbc915bd814fc96fbfbd607d7efd7d8724eada | portado em `kf context-guard` (paridade 28 casos, ~40× mais rápido); `KF_RS=1` no comando do hook; `.py` fica como fallback |
| `da-stop.py` | rust | be5cc84634d7ddccb0d93062ae2b94ea902e9bfcb695c36c01bc5836ad28b014 | portado em `kf da-stop` (paridade 20 casos); `KF_RS=da-stop`; `.py` fica como fallback |
| `doc-list.py` | rust | 97a16ff8324e3b5831b9d8fcd1c5a58f919f3966413572ab75037cb2fb5867c3 | portado em `kf doc-list` (crate `kf-doc`, paridade 17 casos); `KF_RS=doc-list`; só com `--root`; `.py` é shim `kf_shim` |
| `doc-move.py` | rust | a1faa7b5f70111cf86604778cd5296dfd3f165d5e69e9dceea6f00f014a53f9c | portado em `kf doc-move` (crate `kf-doc`, paridade 18 casos); `KF_RS=doc-move`; só com `--root`; `.py` é shim `kf_shim` |
| `doc_ops.py` | python |  | biblioteca de sp-list/sp-move `--tipo dr|dp`; coberta por `kf-doc` (`doc-list`/`doc-move`); fica em Python como biblioteca (ADR 0009 §2: módulos quentes importados por Python não se migram) |
| `dr-check.py` | rust | 8f20268766a2f5b1dcf21461d617f1f5d9b39c70db792c0b7d1a09268f16df06 | portado em `kf dr-check` (paridade 17 casos); `KF_RS=dr-check`; `.py` fica como fallback |
| `ds-export.py` | rust | 02d9ae2ff7f510b845381090a628d4990958fba92ec1940506f93ba0a36aa826 | portado em `kf ds-export` (crate `kf-ds`, paridade ≥18 casos com conteúdo dos ficheiros); `.py` removido |
| `ds-init.py` | rust | 05d41804827bd19ec92fe9c265e07ed0d83aac9cf803e001048d6761b6016127 | portado em `kf ds-init` (crate `kf-ds`, paridade ≥18 casos com conteúdo dos ficheiros); `.py` removido |
| `ds-lint.py` | rust | 1fc613478104f2b5609e5ebad1104015bec851077694a20f9b8837321dcca572 | portado em `kf ds-lint` (crate `kf-ds`, paridade ≥18 casos com conteúdo dos ficheiros); `.py` removido |
| `ds-validate.py` | rust | f16210a32e5bc95b90cf6630a45c9e7c0e852edc6aec7e7ceb679ce8aa0f9001 | portado em `kf ds-validate` (crate `kf-ds`, paridade ≥18 casos com conteúdo dos ficheiros); `.py` removido |
| `ds-verify.py` | python |  | orquestração (Popen/urllib/Node/Playwright/Lighthouse): fica Python, listado para orquestração |
| `ds_core.py` | python |  | biblioteca importada por `ds-verify.py` (`_valores`, `px`); o `kf-ds` tem a sua cópia em Rust; fica em Python enquanto o `ds-verify.py` existir |
| `handoff.py` | python |  | depende de bibliotecas Python (`loop_estado`, `painel_backend`, `sp_fila_estado`); fica em Python, ver `docs/contratos-orquestracao.md` |
| `handoff_pane.py` | python |  | depende de bibliotecas Python (`loop_estado`, `painel_backend`, `sp_fila_estado`); fica em Python, ver `docs/contratos-orquestracao.md` |
| `handoff_resume.py` | python |  | depende de bibliotecas Python (`loop_estado`, `painel_backend`, `sp_fila_estado`); fica em Python, ver `docs/contratos-orquestracao.md` |
| `handoff_spawn.py` | python |  | depende de bibliotecas Python (`loop_estado`, `painel_backend`, `sp_fila_estado`); fica em Python, ver `docs/contratos-orquestracao.md` |
| `herdr-e2e-multiprojeto.py` | python |  |  |
| `herdr-spike-agent.py` | python |  |  |
| `herdr_fake.py` | python |  |  |
| `herdr_ops.py` | python |  | biblioteca sem CLI: núcleo portado em `kf-orq::herdr` (`HerdrOps<Exec>`, 10 testes com herdr falso); fica `python` até os consumidores (fila, handoff, painéis) usarem o Rust |
| `kaizen_config.py` | python |  | biblioteca: fica em Python (ADR 0008, emendado pelo 0009); crate `kf-config` serve os comandos `kf`; leitores em caminho quente |
| `kaizen_engine.py` | python |  | biblioteca: fica em Python (ADR 0009, caminho quente ~0,02 ms vs ~1,5-2 ms/chamada `kf`); crate `kf-engine` + `kf engine`, paridade em `test_kf_engine_paridade.py` |
| `kf-bench.py` | python |  | ferramenta de medição (p50/p95), fica em Python |
| `kaizen_hooks.py` | rust | 911b30372f1af0319c091c6806852edaef5889bb67044429e33c584ec071332a | portado em `kf hooks fire` (crate `kf-orq`, paridade 13 casos: `core/scripts/test_orq_hooks_paridade.py`; o bloco `usage:` do argparse não é replicado, só a linha `error:`); `.py` é shim `kf_shim` |
| `kf_demo_factory.py` | python |  |  |
| `kf_errlog.py` | python |  | biblioteca: fica em Python (ADR 0008); sem CLI, importada por 22 scripts (`kf_errlog.instalar`) (caminho quente, sem fronteira de processo); sem `KF_RS` |
| `kf_erros.py` | python |  | biblioteca: fica em Python (ADR 0008); sem CLI, importada por 6 módulos (caminho quente, sem fronteira de processo); sem `KF_RS` |
| `kf_factory.py` | python |  | orquestra painéis/git via bibliotecas Python (`painel_backend`, `sp_painel_estado`); fica em Python, ver `docs/contratos-orquestracao.md` |
| `kf_git.py` | python |  |  |
| `kf_ponte.py` | python |  | ponte Python → `kf` (JSON v1, fallback); fica em Python |
| `kf_guard.py` | rust | 81b36e4c14f454beb1da5892e3197ae93a92325a3c09265429b5f67e896e0545 | portado em `kf guard` (crate `kf-guard`, hook stdin + `diff`; paridade 42 casos de hook e 6 de diff: rc, stderr, log; `gh` falso no PATH); `KF_RS=guard`; shlex posix e realpath à mão; `.py` é shim `kf_shim` |
| `kf_ligados.py` | python |  | biblioteca: fica em Python (ADR 0008); sem CLI, importada por sp-fechar e teste de fonte (caminho quente, sem fronteira de processo); sem `KF_RS` |
| `kf_nomes.py` | python |  | biblioteca: fica em Python (ADR 0008); sem CLI, importada por 4 módulos de painéis (caminho quente, sem fronteira de processo); sem `KF_RS` |
| `kf_orcamento.py` | python |  | biblioteca: fica em Python (ADR 0008); sem CLI, importada por sp_fila_execucao (caminho quente, sem fronteira de processo); sem `KF_RS` |
| `kf_painel_hook.py` | python |  |  |
| `kf_quality.py` | python |  |  |
| `kf_shim.py` | python |  | delegação `.py` → `kf` com fallback Python (usada pelos scripts `rust`) |
| `kf_rust_latencia.py` | python |  | ferramenta de medição (py vs kf), fica em Python |
| `kf_rust_metricas.py` | python |  | ferramenta de medição da migração, fica em Python |
| `kf_release.py` | rust | 84e6ed0996129cec743fb9dc63578cac0c98e837ee7b4f0caa4310e330ee4059 | portado em `kf release plan, prepare, publish` (crate `kf-orq`, paridade 15 casos com repos git reais e `gh` falso: `core/scripts/test_orq_release_paridade.py`); `.py` é shim `kf_shim` |
| `kf_ship_testes_guard.py` | python |  |  |
| `kf_term_arranque.py` | python |  | cola interativa sobre `painel_backend`/`sp_painel_estado` (Python); fica em Python, ver `docs/contratos-orquestracao.md` |
| `kf_term_limpar.py` | python |  | cola interativa sobre `painel_backend`/`sp_painel_estado` (Python); fica em Python, ver `docs/contratos-orquestracao.md` |
| `kf_term_ls.py` | python |  | cola interativa sobre `painel_backend`/`sp_painel_estado` (Python); fica em Python, ver `docs/contratos-orquestracao.md` |
| `kf_term_orq.py` | python |  | cola interativa sobre `painel_backend`/`sp_painel_estado` (Python); fica em Python, ver `docs/contratos-orquestracao.md` |
| `kf_version.py` | rust | cce2e4bcd9bbe32de9037ae931345100665f5446d7f268b1a9c637912652b83a | portado em `kf version` (`kf-core`); paridade pelo canário `test_parity.py::test_caso_version_py_vs_kf_real` (1 caso: a função só lê `package.json`); `KF_RS=version`; `.py` é shim `kf_shim` |
| `loop_estado.py` | python |  | biblioteca com CLI auxiliar: fica em Python (ADR 0008); importada por context-guard, handoff e handoff_resume (caminho quente) e depende de hora local (`HH:MM` do `--fim`, log), sem suporte de fuso no workspace Rust; sem `KF_RS` |
| `michi-checkpoint.py` | rust | 1b4004ab9884405ebaa8c6b2a19e04684a794348f43e7465c31332d20c750ff7 | portado em `kf michi-checkpoint` (crate `kf-michi`, paridade 24 cenários em repos git reais: rc, stdout, store e árvore); `KF_RS=michi-checkpoint`; `.py` é shim `kf_shim` |
| `michi_handoff_auto.py` | python |  |  |
| `modelos.py` | python |  | biblioteca: fica em Python (ADR 0009); crate `kf-modelos` (`pi_cmd`, `endpoint_env`, `contexto_efetivo`); só `cli_args` delega (`KF_RS=modelos`) |
| `open-doc.py` | python |  |  |
| `painel_backend.py` | python |  | orquestração de painéis (subprocess/WezTerm/tmux/herdr/background, ADR 0001); 40+ importadores em caminho quente; fica Python, ver `docs/contratos-orquestracao.md` |
| `parity.py` | python |  |  |
| `plan-validate.py` | rust | 016e54b3f9ed4c57f935e653d36b4b2dd03d7f4b3c4afafafc12c090bce8f78e | portado em `kf plan-validate` (paridade 27 casos); `KF_RS=plan-validate`; `.py` fica como fallback |
| `pr_corpo.py` | rust | 6a0786effb465b5385f090ee5e5388ecdcf348ab92b52b9aa65288dec3885605 | portado em `kf pr-corpo` (crate `kf-pr`, paridade 23 casos: corpo, rc, stderr, `gh`/`node` falsos no PATH); `KF_RS=pr-corpo`; template embutido; `.py` é shim `kf_shim` |
| `pr_fechar.py` | rust | 896dd278a740e6b2b53a11327b1d680a2dfdc91820bcd9e4412d23bd159e418c | portado em `kf pr-fechar` (crate `kf-orq`; gates do perfil e `bloqueado` via `pr_fechar_ponte.py`; paridade 16 casos com `gh` falso: `core/scripts/test_orq_pr_fechar_paridade.py`); `.py` é shim `kf_shim` |
| `pr_fechar_ponte.py` | python |  | ponte do `kf pr-fechar`: gates do perfil e `bloqueado` do SP (depende de `kaizen_engine`/`sp_painel_estado`, ainda Python) |
| `pr_watch.py` | rust | e7028fcb869382a8e763d516878d65752a9dab2ded55d75bfe1f6ea6110fb48b | portado em `kf pr-watch` (crate `kf-orq`, paridade 15 casos com `gh` falso no PATH: `core/scripts/test_orq_pr_watch_paridade.py`); `.py` é shim `kf_shim` |
| `quality-ratchet.py` | rust | 7932a6bc4783f7dbceeeb4ccf421412bc317893322f94a951ddb4289301e2181 | portado em `kf quality-ratchet` (crate `kf-quality`, paridade 25 casos com ruff real); ruff/mypy/eslint/tsc/git por subprocess (`KF_PYTHON` escolhe o Python); `.py` removido |
| `skill-cut.py` | rust | 4c44198aaa82f3da1500458c66470e1408de1e9102453776a896b293c2fecbc5 | portado em `kf skill-cut` (módulo `kf-doc::skill_cut`, paridade 21 casos congelados com conteúdo dos ficheiros); `.py` removido |
| `sp-aprovar.py` | python |  |  |
| `sp-autor.py` | python |  |  |
| `sp-cobertura-diff.py` | python |  |  |
| `sp-decompor.py` | python |  |  |
| `sp-envelhecer.py` | python |  |  |
| `sp-escalao.py` | rust | 2fd67e11eb55afb2d479ef84da6ef4b6da4109ae4752ca15d73ba7339d06bcb0 | portado em `kf sp-escalao` (paridade 28 casos, mini-argparse `kf-sp::pyargs`); `KF_RS=sp-escalao`; `.py` fica como fallback |
| `sp-estado.py` | python |  |  |
| `sp-execucao.py` | python |  |  |
| `sp-fechar.py` | python |  | orquestra painéis/estado via bibliotecas Python (`painel_backend`, `sp_painel_estado`, `kaizen_engine`); fica em Python, ver `docs/contratos-orquestracao.md` |
| `sp-fila-vigiar.py` | python |  | orquestra painéis/git via bibliotecas Python (`painel_backend`, `sp_painel_estado`); fica em Python, ver `docs/contratos-orquestracao.md` |
| `sp-fila.py` | python |  | orquestrador: fica em Python; delega a lógica pura nos módulos `sp_fila_*` |
| `sp-gates.py` | python |  |  |
| `sp-handoff.py` | python |  |  |
| `sp-list.py` | rust | 44f5099bc2199d164381f5198ba1f03cd51e90b54ea3d19721bb5e0a8af302e8 | portado em `kf sp-list` (paridade 16 casos; `KF_HOJE` fixa a data); o dispatcher só entrega ao `kf` com `--root`, `--tipo sp` e `--repo` em `--tree-closed`; aviso do `sp-envelhecer` fica no Python; `KF_RS=sp-list`; `.py` fica como fallback |
| `sp-metricas.py` | python |  |  |
| `sp-move.py` | python |  |  |
| `sp-new.py` | python |  |  |
| `sp-organize.py` | python |  |  |
| `sp-preflight.py` | python |  |  |
| `sp-prova.py` | rust | 11d6e617142595b6331852ffddf697bef52796443e3edccbd7f0a4c6ad773871 | portado em `kf sp-prova` (paridade 25 casos; raiz por defeito = cwd); `KF_RS=sp-prova`; `.py` fica como fallback |
| `sp-provas.py` | python |  |  |
| `sp-report.py` | python |  |  |
| `sp-resume.py` | python |  | orquestra painéis/estado via bibliotecas Python (`painel_backend`, `sp_painel_estado`, `kaizen_engine`); fica em Python, ver `docs/contratos-orquestracao.md` |
| `sp-resumo.py` | rust | a5a6326393b60bf51875df07e1038730b4e073ca795b61d54a99639d8a8f2888 | portado em `kf sp-resumo` (paridade 22 casos, `test_kf_sp_resumo_parity.py`; exige `--root`); `KF_RS=sp-resumo`; shim `kf_shim` |
| `sp-revisor.py` | python |  |  |
| `sp-validate-hook.py` | rust | a427bd89ea95168a6c5d1f6a244bb96584fb015204c8d401cc01035b0ba11cf1 | portado em `kf sp-validate-hook` (paridade nos mesmos fixtures); `KF_RS=sp-validate-hook`; `.py` fica como fallback |
| `sp-validate.py` | rust | 14b6beb528fe2f45283bda585234f8920cc80001ccb48220db081edad7fad7af | portado em `kf sp-validate` (paridade 133 casos, crate `kf-sp`); `KF_RS=sp-validate`; `.py` fica como fallback |
| `sp-vigia.py` | python |  |  |
| `sp-visao.py` | rust | 34d78e90195109712b8992e8a7fd0a1cef5b5e1c0b8006dfbb6d77c69fb9f24d | portado em `kf sp-visao` (paridade 28 casos, `test_kf_sp_visao_parity.py`; erro de UTF-8 inválido tem texto próprio); `KF_RS=sp-visao`; shim `kf_shim` |
| `sp_aprovacao.py` | python |  |  |
| `sp_carregar.py` | python |  |  |
| `sp_disco.py` | python |  | biblioteca: fica em Python (ADR 0008); crate `kf-disco` serve os comandos `kf`; locks em caminho quente |
| `sp_escalada.py` | python |  |  |
| `sp_estado_base.py` | python |  | biblioteca base de estado de SP, importada por `sp_painel_estado`, `kf_painel_hook` e `sp_fila_vigiar` (caminho quente, sem fronteira de processo); fica Python (ADR 0009 §2) |
| `sp_estado_migracao.py` | python |  |  |
| `sp_fila_estado.py` | rust | beeb3178a0048848789038a9847d327357682335485df4a9a6d03ccd9dce9be9 | lógica pura em `kf sp-fila plano|limite|relatorio|estado-migrar` (contrato `docs/sp-fila-contrato.md`, paridade 16 fixtures); `KF_RS=sp-fila` via `kf_ponte`; o `.py` fica como fallback |
| `sp_fila_execucao.py` | python |  | painéis/terminal/subprocess: fica em Python |
| `sp_fila_nucleo.py` | python |  | painéis/terminal/subprocess: fica em Python |
| `sp_fila_paineis.py` | python |  | painéis/terminal/subprocess: fica em Python |
| `sp_fila_plano.py` | rust | 9d9f0ee9b086d2e529f8a16c9cfd5e94e5bd8de8609d2efa777061ef6dcd1311 | lógica pura em `kf sp-fila plano|limite|relatorio|estado-migrar` (contrato `docs/sp-fila-contrato.md`, paridade 16 fixtures); `KF_RS=sp-fila` via `kf_ponte`; o `.py` fica como fallback |
| `sp_fila_relatorio.py` | rust | 4a5dc589cb5e40926a3d83bf06d00e973ba49073ea438fd964a7312866c40bae | lógica pura em `kf sp-fila plano|limite|relatorio|estado-migrar` (contrato `docs/sp-fila-contrato.md`, paridade 16 fixtures); `KF_RS=sp-fila` via `kf_ponte`; o `.py` fica como fallback |
| `sp_fila_testlib.py` | python |  |  |
| `sp_fila_vigiar.py` | python |  | orquestra painéis/git via bibliotecas Python (`painel_backend`, `sp_painel_estado`); fica em Python, ver `docs/contratos-orquestracao.md` |
| `sp_indice.py` | python |  | fica em Python: módulo importado (sp-list, sp-estado, sp-metricas, …) com cache só em processo, sem CLI nem contrato `kf`; o equivalente Rust (listar + frontmatter) nasce dentro dos comandos que o usam |
| `sp_journal.py` | python |  |  |
| `sp_leitura.py` | python |  | biblioteca: fica em Python (ADR 0009); `kf engine frontmatter` tem paridade |
| `sp_list_mod.py` | python |  |  |
| `sp_painel_estado.py` | python |  | biblioteca de leitura/escrita do estado de painel de SP, ~30 importadores em caminho quente e apoia-se nos locks de `sp_disco`; fica Python (ADR 0009 §2) |
| `sp_progresso.py` | python |  |  |
| `sp_validate_casos.py` | python |  | casos de contrato partilhados (.py / `kf`) de `sp-validate*` |
| `sp_vigia.py` | python |  |  |
| `sp_vigia_reacao.py` | python |  |  |
| `tab-title.py` | python |  |  |
| `wez.py` | python |  |  |
| `wt_redirect.py` | python |  |  |

## Decisão final da orquestração

As famílias `painel_backend`, `wez`, `sp_vigia`, `kf_factory`, `handoff*`, `herdr_*` e `kf_term_*` **ficam em Python** (ADRs em `docs/adr/0001`-`0007`). Medições e % migrada: [`rust-migracao-relatorio.md`](rust-migracao-relatorio.md).

## Shim `kf_shim` (12 scripts `rust`, 2026-11-29)

Autorização do BMS: SP `kaizenflow-fechar-portados-2026-11-29` (programa `kaizenflow-rust-completa-2026-11-29`). Os 12 `em-migração` passaram a `rust` com o sha256 do `.py` atual.

- O `.py` mantém o corpo Python (os testes importam-no) e, em `__main__`, delega primeiro em `kf <cmd>` via `core/scripts/kf_shim.py` (stdio herdado). Sem binário, `KF_RS=0|off` ou argv que o `kf` não cobre: corre o Python (fallback até ao SP `remocao-fallback`).
- `context-guard`: só sem argumentos (hook). `sp-list`: só os argv de `sp_list_cobre` (espelha o dispatcher JS). `sp-escalao`, `sp-prova`, `sp-validate`: saída capturada, e rc≠0 recua para o Python (que regista o erro em `kf_errlog`).
- `sp_fila_estado|plano|relatorio` são bibliotecas: ficam sem shim, o `kf_ponte` mantém o canário `KF_RS=sp-fila`.
- O dispatcher JS e o `kf_ponte` mantêm `KF_RS` explícito; passar a «kf por defeito» é do SP `remocao-fallback`.

## Shim `kf_shim` (13 scripts `rust`, 2026-11-30)

Autorização do BMS: SP `kaizenflow-nativo-pendentes-2026-11-29`. Os 13 `em-migração` passaram a `rust` com o sha256 do `.py` atual; `doc_ops.py` fica `python` (biblioteca).

- Mesmo padrão: o `.py` mantém o corpo Python e delega em `__main__` via `kf_shim.delegar(<cmd>)`, sem `so_se` (o `kf` cobre todo o argv) e sem recuo silencioso: só não delega sem binário ou com `KF_RS=0|off`.
- `sp-resumo` é o único com `recuar_se_erro=True` (mantém o registo em `kf_errlog`); `guard` recebe o JSON do stdin no próprio `kf`.
- `pr_fechar` deixou de usar `pr_fechar_ponte.py`: gates e `bloqueado` são nativos (`kf-config`/`kf-sp`/`proc`).

## Decisão final das bibliotecas

As bibliotecas `kaizen_config`, `modelos`, `sp_disco` e `kaizen_engine` **ficam em Python** (ADR 0008, emendado pelo 0009: API completa em Rust, módulos quentes ficam `python`): a paridade existe só na fronteira CLI (`kf config|modelos|disco --json`), não na API dos módulos, e os importadores Python estão em caminho quente. Nenhum `.py` de biblioteca é marcado `rust`, convertido em shim ou apagado sem autorização explícita do BMS (`docs/rust-migracao-relatorio.md`, §Em aberto).

## Binário `kf` fresco nos testes de paridade

`test_parity._kf_bin()`: se já há binário (`release`, senão `debug`), corre `cargo build` desse perfil uma vez por sessão (incremental: no-op se fresco, recompila se mudou algum `.rs`/`Cargo.*`), por isso não há módulo Python a migrar. Sem `cargo` ou com build falhado, falha com a instrução. `KF_BIN` explícito é respeitado sem recompilar. Sem binário: skip, como antes (CI sem Rust não compila).
