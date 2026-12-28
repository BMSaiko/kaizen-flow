# Architecture decision records

Python is gone from the repo ([0014](0014-tudo-para-rust.md)); older records are kept as history.

| ADR | Decision | Status |
|---|---|---|
| [0001](0001-painel_backend.md) | `painel_backend` stays in Python | overtaken: no `.py` left (0014) |
| [0002](0002-wez.md) | `wez` ported to Rust | revised; `kf wez` no longer exists |
| [0003](0003-sp_vigia.md) | `sp_vigia` stays in Python | superseded by 0010 |
| [0004](0004-kf_factory.md) | `kf_factory` stays in Python | superseded by 0010 |
| [0005](0005-handoff.md) | `handoff*` stays in Python | partly superseded by 0012 |
| [0006](0006-herdr.md) | `herdr_*` stays in Python | overtaken: no `.py` left (0014) |
| [0007](0007-kf_term.md) | `kf_term_*` stays in Python | superseded by 0011 |
| [0008](0008-bibliotecas.md) | Config, model and disk libraries stay in Python | superseded by 0014 |
| [0009](0009-bibliotecas-rust.md) | Full Rust API, in-process Python modules kept | superseded by 0014 |
| [0010](0010-remover-factory-orquestracao.md) | Remove the factory and autonomous orchestration | accepted |
| [0011](0011-sp-fechar-rust-emenda-0008-0009.md) | `sp-fechar` in Rust | accepted |
| [0012](0012-handoff-rust-emenda-0005.md) | `handoff` and `sp-handoff` in Rust | accepted |
| [0013](0013-motor-python-removido.md) | `kaizen_engine.py` deleted | accepted |
| [0014](0014-tudo-para-rust.md) | Everything moves to Rust | accepted |
| [0015](0015-three-phase-cuts.md) | Three required phases, cuts in the SP, review per repo | accepted |
| [0016](0016-three-michi-phases.md) | michi has three phases | accepted |

## Template
Status, Context, Decision, Alternatives, Consequences.

## 0001 Stack
kaizen-flow is written in Rust: see [0014](0014-tudo-para-rust.md).

## Status
proposed | accepted | superseded

## Review trigger
A new or changed decision needs a new ADR in this folder, with Context, Decision, Alternatives and Consequences.
