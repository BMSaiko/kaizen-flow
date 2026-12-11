# ADR 0010: remover a fábrica e as orquestrações autónomas

**Estado:** aceite (2026-11-30) · **Substitui:** [ADR 0003](0003-sp_vigia.md), [ADR 0004](0004-kf_factory.md) (parcial: `kf_term_orq`) · **Contexto:** SP `kaizenflow-remover-factory-orquestracao-2026-11-30` (programa `kaizenflow-sem-orquestracao-2026-11-30`, depois de `kaizenflow-remover-sp-fila-2026-11-30`).

## Contexto
A fábrica (`/factory`, `kf_factory.py`, `VISION.md`, `sp-visao`/`sp-decompor`) e o orquestrador de painéis (`orq`: `kaizen term orq`, skill `/orq`, `sb pane`) existiam para encadear SPs sem intervenção. Na prática o BMS lança os SPs à mão (`/michi`, `sp-handoff --spawn`, `kaizen term michi`) e lê o estado com `kf sp-estado --listar`. O encadeamento por fila já tinha saído (SP pai, PR #275): ficaram peças órfãs — a fábrica sem fila para conduzir, o `orq` sem fila para orquestrar, e `michi-orquestracao.md` a apontar para um «driver» e um «vigia» que já não existiam. Custo de manutenção: 3 línguas (Python, JS, Rust), testes próprios, catálogo de EC/UC, docs e um caminho `--factory` no `demo`.

## Decisão
1. **Sai a fábrica:** `kf_factory.py`, `kf_demo_factory.py`, `kf_orcamento.py`, `sp-visao.py`, `sp-decompor.py` + testes; `bin/commands/factory.js`, `bin/commands/vision.js`, ramo `--factory` do `demo`, registos em `bin/kaizen.js`; `sp_visao` no crate `kf-sp` e o subcomando `kf sp-visao`; skill `vision`, comando `factory`, referências `visao.md`/`decompor.md` do `super-prompt`; `docs/factory*.md`.
2. **Sai o orquestrador de painéis:** `kf_term_orq.py` + teste, subcomando `kaizen term orq`, skills `orq`, `sb pane`, EC/UC próprios (`EC-051`/`UC-032`), tecla `o` do `docs/wezterm-term.lua`.
3. **Saem os restos da fila:** `sp_fila_testlib.py` (fixtures), a tecla `f` (`term fila`) do `wezterm-term.lua`, `docs/term.md` e dos docs que descreviam comportamento do vigia/orquestrador.
4. **Fica** o que o michi, o encadeamento e o ship usam: `kf michi-checkpoint` (, crate `kf-michi`), `handoff*`/`sp-handoff.py`, `painel_backend.py`/`herdr_ops.py`/`sp_painel_estado.py`/`kf kf-painel-hook`/`kf hooks`, `pr_watch.py`/`pr_fechar.py`, `kf release`, o crate `kf-orq` (nome histórico), `kaizen term ls|michi|limpar|retomar`, `kaizen demo` (sem `--factory`) e a chave `orcamento` do `kaizen.config.json` (contrato de config: `kaizen_config.orcamento()` e `kf-config` mantêm o parse, sem consumidor desde a remoção da fila).
5. **Nomes de estado não se mudam aqui:** a raiz `<HOME>/.claude/sp-fila` e `SP_FILA_ROOT` continuam (o `sp_painel_estado.py` está vivo); renomear é trabalho próprio, sem ganho funcional.

## Consequências
- Menos uma skill de comando (`/factory`), menos um caminho de código no `demo`, menos um subcomando de terminal; `/michi` passa a ser o único ponto de entrada de um SP e `sp-handoff --spawn` o único encadeador de painéis.
- O ADR 0004 (`kf_factory`) e o ADR 0003 (`sp_vigia`, morto com a fila) ficam no histórico marcados `Substituído por 0010`; o ADR 0007 (`kf_term_*`) mantém-se para `arranque`/`limpar`/`ls`.
- `kf_erros.classificar_falha` e os campos `motivo`/`retoma_em` do estado do painel ficam sem escritor (eram do vigia); `kf sp-resume` continua a honrá-los se existirem. Código morto conhecido, a remover em SP próprio, tal como a leitura de `<HOME>/.claude/sp-fila/*/fila.json` em `rust/kf-orq/src/pr_fechar.rs`.
- O capítulo «budget» de `docs/usage-and-cost.md` passa a descrever o contrato da chave, não um loop activo.

## Rever quando
Volver a haver mais SPs em paralelo do que o BMS lança à mão, ou um modo «fila» voltar a ser pedido explicitamente — então reabrir como decisão nova (o histórico está no ADR 0004 e no git), não como restauro.

> Nota posterior (SP `kaizenflow-rust-ciclo-sp`): `sp_painel_estado.py` foi portado para Rust (crate `kf-sp`) e removido; os itens 4 e 5 ficam históricos quanto a esse ficheiro.
