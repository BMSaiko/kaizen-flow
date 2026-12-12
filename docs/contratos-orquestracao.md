# Contratos da orquestração (SP `kaizenflow-orquestracao-2026-11-29`)

Contrato de cada grupo antes do porte para o binário `kf`: argv, stdout, rc, ficheiros tocados, processos lançados. Fronteira de processo; os `.py` ficam como fallback. Paridade = mesmos casos contra `.py` e `kf`, com `herdr_fake` no lugar do CLI `herdr`.

Estado dos grupos: hooks · terminal · handoff · PR (por escrever).

## Grupo hooks: `kf hooks fire` (antes `kaizen_hooks.py`)

- argv: `fire <evento> [--slug S] [--project P] [--de X] [--para Y] [--path P] [--phase all|pre|post]`; repo = `KAIZEN_REPO` (Rust: ou o diretório atual).
- Contexto: env `KAIZEN_EVENT` + `KAIZEN_<CHAVE>` e JSON no stdin (`{"event": …, chaves por ordem slug, project, de, para, path}`, só as dadas).
- Execução: `/bin/sh -c cmd` com cwd = repo; `pre` = bloqueantes, `post` = informativos, `all` = ambos; condição `if` compara `str()`.
- stdout vazio; stderr `aviso: <msg>` (informativo falhou) ou `bloqueado: <msg>`; rc 0 ok, 1 bloqueou, 2 uso.
- Ficheiro tocado: `~/.claude/kaizen-hooks.log` (`<UTC> <evento> <modo> ok|FALHOU <repr cmd> <detalhe>`).

## `herdr_ops.py` → `kf_orq::herdr`

- Biblioteca sem CLI: `HerdrOps<E: Exec>` (executor injetável, como o `run` do Python); `Real` corre `herdr <argv>` com timeout de 120 s.
- Mesmas operações e argv do `.py` (`pane list|run|split|rename|close|read`, `workspace list|create`, `tab create|focus`, `agent list|wait|prompt|rename`, `report-metadata`).
- Erros: `HerdrErro{code,msg}` (`sem_herdr`, `resposta_vazia` ou o `code` do herdr); `json` devolve `{}` em falha; `out` falha com rc≠0.
- Paridade: testes Rust com herdr falso espelham `test_herdr_ops.py`; só passa a `em-migração` quando um consumidor Rust a usar.

## Grupo terminal: `kf_term_*` (portado para `kf term`, ADR 0011)

- `kf_term_ls|limpar|arranque` são cola interativa (`input()`, confirmações) sobre `painel_backend` e `kf_nomes` (Python) e `sp_painel_estado` (portado para Rust, crate `kf-sp`) (ADR 0001, 0007, 0008). Portar sem essas bibliotecas obrigava a reimplementá-las ou a chamar o Python por processo em cada passo: custo sem ganho.
- Contrato de superfície (a preservar): `ls [--json] [--fila F]`, `limpar|retomar [--apply] [--sim] [--slug S]`, `arranque [--slug S] [--sim]`; rc 0 ok, 1 falha de backend/estado, 2 uso.
`kf_term_*` está portado (`kf term`, ADR 0011) e o python-zero removeu todos os `.py`: não há seleção Python/Rust; estes comandos vivem no Rust (`kf-orq::pane_backend` para `painel_backend`).

## Grupo handoff: `handoff*.py` (portado para Rust; `.py` ficam como fallback)

- `handoff_pane.py` ↔ `rust/kf-vault/src/cmd/handoff_pane.rs`: biblioteca sem CLI (`send_*`/`send_confirmed`, `check_prompt`, `read_screen`, `wait_idle`, deteção de backend, `pane_exists`, lock, lançamento detached); consumidores Rust: `handoff.rs`, `sp_handoff.rs`, `pane_launch.rs`. Paridade: 20 testes cargo vs 33 do `test_handoff_pane.py` (mapeamento por testes, não 1:1).
- `handoff_spawn.py` ↔ `rust/kf-vault/src/cmd/handoff_spawn.rs` (`kf sp-handoff --spawn`); as primitivas de painel (`_spawn_pane`/`_wait_prompt`/`_send_line`) vivem em `kf-orq::pane_backend` + `handoff_pane::send_confirmed`. Paridade: 20 testes cargo vs 6 do `test_handoff_spawn.py`.
- `painel_backend.py` ↔ `kf-orq::pane_backend` (trait `Backend` + Wezterm/Tmux/Herdr/Background, runner injetável) e `kf pane` (`pane_cli`). Paridade: 22 testes cargo vs 42 do `test_painel_backend.py`. `Herdr::send` fica com o defeito do trait (False): o envio confirmado de herdr vive em `handoff_pane::send_confirmed`, igual ao Python que roteia herdr por `_send_line`.
- Os `.py` ficam como fallback até os consumidores Python fora do âmbito serem portados (lista em `docs/rust-migracao.md`).
- Superfície a preservar: ficheiro de handoff em `knowledge/`, prompt de continuação, `/clear` no painel, rc 0/1; nas primitivas, abrir painel, esperar o prompt e submeter uma linha com Enter confirmado.

## `kf release` (antes `kf_release.py`) (`kf-orq/src/release.rs`)

- argv: `plan [--repo D] [--data AAAA-MM-DD]` · `prepare [--repo D] [--gate CMD]... [--data D] [--base B]` · `publish [--repo D] [--base B] --confirmo`; uso inválido rc 2.
- git/gh por processo (`git -C <repo>`, `gh pr create` com cwd = repo); gates com split estilo shlex (posix), sem shell.
- stdout igual ao `.py` (versão, secção do CHANGELOG, prova dos gates, URL do PR); rc 0 ok, 1 gate vermelho, 2 nada a lançar, 3 sem `--confirmo`, 4 recusado, 5 git/gh falhou.
- Ficheiros tocados: `package.json` (primeira ocorrência de `"version"`), `CHANGELOG.md`; ramo `agent/release-x-y-z`; tag `vX.Y.Z` só em `publish`.
- Paridade: `core/scripts/test_orq_release_paridade.py` (repos git reais em tmp, origem bare, `gh` falso): 15 casos.

## `kf sp-fechar` (portado, ADR 0011); `kf sp-resume`, `kf sp-preflight` e `kf sp-journal` portados

- `kf sp-resume`, `kf sp-preflight` e `kf sp-journal` são Rust (`kf-sp`): lock via `kf-disco`, pausa por quota/rede via `kf-sp::painel_estado`, formato EC via `kf_erros`. Os `.py` foram removidos.
- `kf sp-fechar` (Rust, `kf-orq::sp_fechar`): gates, context-budget, `done`, `COMMIT_*.md`; sincronia vault↔`core/` por `KAIZEN_SOURCE` ou `kf_ligados::package()`; o estado de painéis é stub, como no Python.
- Régua «só portar o que não depende de bibliotecas Python»: `sp-fechar` não cumpre sem reimplementar ou chamar o Python por processo em cada passo (ADR 0001, 0007, 0008). `painel_backend` já tem porte Rust (`kf-orq::pane_backend`); `sp_painel_estado` foi portado para o crate `kf-sp`.
- Superfície a preservar: `kf sp-resume [<slug>] [--from F] [--restart [--sim]] [--lock|--unlock]`, rc 0/1/2 (EC-029, EC-016/017, EC-046); `sp-fechar <slug>`.
