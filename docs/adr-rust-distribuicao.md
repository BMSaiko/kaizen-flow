# ADR: distribuição do binário Rust `kf`

**Estado:** aceite (2026-11-28) · **Contexto:** [[kaizenflow-rust-scaffold-2026-11-27]], programa de migração gradual Python → Rust por fronteira de processo.

## Decisão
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
