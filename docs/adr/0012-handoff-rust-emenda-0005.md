# ADR 0012: `handoff` e `sp-handoff` em Rust (substitui o ADR 0005 nessa fronteira)

Estado: aceite (2026-12-06, ao documentar o estado do código; port feito em `fe066d7`, ajuste em `d7855d9`, script removido em `1041488`).

## Decisão
- handoff passou a `kf handoff` (`rust/kf-vault/src/cmd/handoff.rs`) e sp-handoff a `kf sp-handoff` (`rust/kf-vault/src/cmd/sp_handoff.rs`, `--spawn` em `handoff_spawn.rs`). Os scripts e os testes Python da dupla (test_handoff, test_sp_handoff) foram removidos; os testes passam a `#[test]` nos módulos Rust.
- Continuam em Python: handoff_pane, handoff_spawn. Ambos continuam sincronizados no vault.
- Emenda (2026-12-08, SP `kaizenflow-port-rust-engine-callers-handoff-remocao-2026-12-05`): handoff_spawn foi podado às primitivas de painel (`_spawn_pane`, `_pronto`, `_wait_prompt`, `_send_line`, 217 → 54 LOC) consumidas por painel_backend e pelo pendentes do vault; o `spawn` de SPs passou a ser só o `kf sp-handoff --spawn` (`handoff_spawn.rs`, 20 `#[test]`), e o pendentes passou a chamar `kf sp-handoff --spawn --json`.
- Emenda (2026-12-08, SP `kaizenflow-port-rust-engine-callers-handoff-remocao-2026-12-05`): handoff_resume e test_handoff_autoconsumo foram removidos — a porta `kf handoff-resume` (`rust/kf-vault/src/cmd/handoff_resume.rs`, com a retoma de loop em `loop_state::resume_order`) já cobria o comportamento e o hook do vault chamava o `kf`. Inverte a lista acima por decisão do BMS.
- O ADR 0005 fica substituído só nesta fronteira; mantém-se válido para o resto da família `handoff*`.

## Porquê (o que mudou desde o 0005)
- O 0005 media o ganho ficheiro a ficheiro e concluiu «terminal, evento raro, sem spike». O port aconteceu à mesma com o crate `kf-vault` a cobrir a família: a fronteira passou a ser o binário `kf`, não a linguagem.
- Ganho real fora da latência: um só executável para instalar e ligar, testes no mesmo sítio que o código, e o comportamento em pi (`/new`, perfil do pi obrigatório) deixou de depender de `python -I` no arranque do painel.
- O argumento de testabilidade do 0005 mantém-se: teclas num terminal real continuam a exigir prova manual (WezTerm/herdr/tmux). Os testes Rust cobrem argv, backends, locks por painel, `--consume` e o limite de 45 linhas do corpo.

## Consequências
- `docs/rust-migracao.md`: handoff passa a `rust`; `docs/handoff.md` descreve `kf handoff`/`kf sp-handoff`.
- O vault deixou de sincronizar handoff, sp-handoff e handoff_resume; handoff_pane e handoff_spawn continuam a sincronizar.
- `docs/adr/0005-handoff.md` passa a indicar o estado `substituído em parte`.

## Rever quando
- O handoff_pane (e as primitivas que handoff_spawn hoje expõe) ficarem sem callers no vault: seguem o caminho do ADR 0011 (apagar o script quando a porta `kf` já cobre o comportamento).
