# ADR: distribuição do binário Rust `kf`

**Estado:** revisto (2026-12-22, ver a secção seguinte); decisão original de 2026-11-28 · **Contexto:** SP rust-scaffold, programa de migração gradual Python → Rust por fronteira de processo.

## Revisão 2026-12-22: só binário pré-compilado
Sem camada Node, a instalação é o binário `kf-x86_64-unknown-linux-gnu` e o `.sha256` anexados à release da tag (`release.yml`, runner `ubuntu-22.04` para aceitar glibc mais antiga). `kf self-update` descarrega da última release quando não há clone local e confirma o checksum; com clone, continua a instalar a partir das fontes (fluxo de desenvolvimento). `KAIZEN_FLOW_RELEASE_URL` muda a origem (testes). Só Linux x86_64. A tag continua a ser decisão humana.

## Decisão original (substituída)
O pacote npm leva as **fontes** (`rust/`, sem `target/`) e o dispatcher (`bin/kf-dispatch.js`). O binário `kf` é **opcional**: quem tem toolchain faz `cargo build --release --manifest-path rust/Cargo.toml`; sem binário (ou sem `KF_RS`), cada comando cai no `.py`. Binários pré-compilados por plataforma ficam para um filho próprio (artefactos de release), quando houver comandos Rust que valha distribuir.

## Porquê
- **Toolchain no destino:** exigir `cargo` a quem instala quebra Linux/Windows/macOS sem Rust; como o fallback é o `.py`, nada deixa de funcionar.
- **Plataformas:** pré-compilar já obriga a matriz de release (Linux, Windows, macOS × x86/arm) e a assinatura; prematuro com um só comando de exemplo (`version`).
- **Tamanho:** fontes são ~KB; binários seriam MB por plataforma no tarball.
- **Reverter:** retirar o nome de `KF_RS` basta; nada em Python depende de `rust/`.

## Consequências
- `bin/sync-manifest.json` ganha `native: ["rust"]`: peças só do repo, fora do sync do vault; `package.json` `files` inclui `rust` e exclui `rust/target`.
- A versão do `Cargo.toml` tem de igualar a do `package.json` (testado em `core/scripts/test_kf_version.py`).
- Rever esta decisão quando existir o primeiro comando Rust com ganho real (pré-compilados via release).

## Comandos em migração
| Comando | Estado | Canário |
|---|---|---|
| `version` | portado (scaffold) | `KF_RS=version` |
| `context-budget` | portado (piloto): mesmo stdout e rc que `core/scripts/context-budget.py` | `KF_RS=context-budget` |

Canário: `KF_RS=context-budget kaizen context-budget` corre o `kf` se o binário existir; sem `KF_RS` (ou sem binário) corre o `.py`. `KF_BUDGET_ROOT` e `KF_BUDGET_MEMORY` fixam a raiz e o `MEMORY.md` nos dois lados (o `.py` deduz-os do caminho do script e de `HOME`; o `kf` usa o cwd e `HOME`). Paridade: `cargo test --manifest-path rust/Cargo.toml golden_context_budget` (casos em `core/scripts/fixtures/parity-context-budget/`); o `.py` aposentou com CI verde (SP `kaizenflow-nativo-testes-2026-11-29`). Reverter: tirar o nome de `KF_RS`.
