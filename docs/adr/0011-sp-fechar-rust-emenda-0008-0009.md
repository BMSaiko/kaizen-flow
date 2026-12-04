# ADR 0011: sp-fechar em Rust (emenda aos ADR 0008 e 0009)

Estado: aceite (2026-12-04, autorização explícita do BMS no grill do SP `kaizenflow-port-rust-sp-fechar-kaizen-engine-rust-2026-12-04`).

## Decisão
- `sp-fechar` passa a `kf sp-fechar` (`kf-orq::sp_fechar`); `sp-fechar.py`, `kf_git.py` e `kf_ligados.py` e os seus testes foram removidos (substituídos por `rust/kf-orq/tests/sp_fechar.rs`).
- Emenda ao ADR 0008/0009: `kaizen_engine.py` deixa de ser «fica em Python» como destino final; sai por fatias, apagando cada `.py` que já tem braço `kf` e portando o resto (`doc_ops`, `sp-organize`, `sp_indice`, `sp_progresso`, `kf_term_*`). `load()` é carregador de módulos, não `kf engine`: repontar para o CLI não serve.
- `wt_redirect.py` e `sp-gates.py` ficam até `sp-gates.py` ser apagado (depende de `worktree_do_sp`).
- Orçamento de latência: ≤ 5 ms por chamada `kf engine`, medido na fase final.

## Sincronia
- core = `$KAIZEN_SOURCE/core` ou `kf_ligados::package()/core`; vault = toplevel git do `--commit-dir`. Correr de um cwd sem `scripts/` não dá falso «por ligar».
