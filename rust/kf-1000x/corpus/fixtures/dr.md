# DR — skill /1000x (2026-12-06)

> **Scope Gate:** Delta (alvo estreito: criar uma skill; spike das ferramentas já feito hoje)
> **Orçamento:** 8 leituras, 4 greps, 6 comandos de medição; parou porque as 3 perguntas da Síntese têm resposta com fonte.

## Síntese
- **Onde cai:** skills que seguem o kaizen flow vivem em `kaizen-flow/core/skills/<nome>/SKILL.md` (auditar, da, dp, dr, grill-me, kf-ship, michi, pr-fase, release, resume…), e são espelhadas no vault em `.claude/skills/`. `manutencao`, `ronda` e `dead-code` existem só no vault (`.claude/skills/manutencao/SKILL.md:1`). A `/1000x`, por ser parte do workflow kaizen flow, nasce em `core/skills/1000x/` no repo `kaizen-flow`.
- **Padrão a copiar:** `manutencao` deriva da `ronda` (grill de permissões, lock por repo, log por volta, notificação, «Nunca»), com definições e critério de aceitação por ação (`.claude/skills/manutencao/SKILL.md:12-20`): `Otimizar` = medição antes/depois; `Limpar` = sem referências; `Refactorizar` = testes iguais antes e depois. Os 4 modos da `/1000x` mapeiam: `speed`→Otimizar, `prune`→Limpar+Simplificar, `prop`/`prove` são novos.
- **Código morto já tem mão:** `dead-code` (`.claude/skills/dead-code/SKILL.md:1-24`) deteta com `cargo check`/vulture/knip, aprova por lote e nunca commita; o `prune` estende-o com cobertura + mutação + diff de comportamento.
- **Ferramentas (spike de hoje, verificado):** `hyperfine 2.0.0`, `cargo-mutants 27.1.0`, `cargo-llvm-cov 0.9.3`, `kani 0.68.0` (setup feito), tudo em `~/.cargo/bin`. `cargo llvm-cov` corre o workspace do `kaizen-flow/rust` (24 crates, ~64 mil linhas) mas `kf --test engine_latency` falha por instrumentação (`rust/kf/tests/engine_latency.rs:36`, limite 5 ms): excluir no gate do prune.
- **Kani:** harness provado em `kf-core::context_guard::state` (`kf-core/src/context_guard.rs:243`) para `tokens >= limit`; a monotonia com `f64` não terminou em 500 s; `#[kani::unwind(8)]` é obrigatório por causa do `memcmp`.
- **Baseline de speed (hyperfine, saída 0):** `sp-list --root` 188 ms, `sp-preflight` 155 ms, `doc-list dp --all` 94 ms, `link --check` 58 ms, comandos leves ~4 ms (`kf config all` 1,4 ms).
- **Respeitar:** código novo só Rust, inglês, sem comentários; sem `Agent`; sem `AskUserQuestion` em loops; commit/merge só autorizado; SP em Doing com worktree; gates executáveis no frontmatter (`kf sp-fechar` exige `gates:`).
- **Arriscado:** (1) `prune` sem gate completo parte funcionalidade; (2) `proptest` não está em nenhum `Cargo.toml` do workspace; (3) cobertura e mutação demoram em 64 mil linhas: precisam de corte por crate e de cache; (4) código novo do kf só em Rust: os helpers da skill têm de ser um subcomando Rust, não Python.

## Padrões de erro
Não consultado (nunca bloqueia).

## Contexto temporal
Hoje: grill feito (4 modos, encaixe em auditar/pós-fix/ronda/manutencao/a pedido, gates), spike das ferramentas e do Kani, baseline, postura «delirante» (meta máxima, sem «não é realista») e entregável definido como a skill chamada depois (`.claude/projects/.../memory/skill-1000x-delirante.md`).

## Perguntas abertas
1. Subcomando Rust do kf (`kf 1000x ...`) para bench, cobertura, mutação, diff e Kani: novo crate `kf-1000x` ou dentro de `kf-quality`? (recomendado: crate novo, isolado e sem dependências do vault).
2. Onde fica o estado do loop (`loop_estado.py` é Python legacy): estado em `.kaizen/estado/` com JSON escrito pelo binário Rust.
3. Como entra no `/auditar` (fases 5-7) e no hook pós-fix sem custo extra por defeito: só `prop`/`prove` e só nos ficheiros alterados.

## Lacunas
- Não verificado como o `/auditar` é estendido por skill externa (ler `core/skills/auditar/SKILL.md` no DP).
- `proptest` não foi instalado nem testado no workspace.

## Confiança
medium (3 fontes concordam no encaixe e nas ferramentas; as perguntas abertas ainda não têm fonte).

## Tool Audit
Bash (ls, sed, hyperfine, cargo), leitura de `SKILL.md` de manutencao/dead-code, repo `kaizen-flow`.
