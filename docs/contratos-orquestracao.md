# Contratos da orquestração (SP `kaizenflow-orquestracao-2026-11-29`)

Contrato de cada grupo antes do porte para o binário `kf`: argv, stdout, rc, ficheiros tocados, processos lançados. Fronteira de processo; os `.py` ficam como fallback. Paridade = mesmos casos contra `.py` e `kf`, com `herdr_fake` no lugar do CLI `herdr`.

Estado dos grupos: fila (contrato escrito; porte por fazer) · hooks · terminal · handoff · PR (por escrever).

## Grupo 1 — fila

Já em Rust (`docs/sp-fila-contrato.md`): lógica pura (`plano`, `limite`, `relatorio`, `estado-migrar`). Este SP porta o resto: o orquestrador, o `seguinte`, o lançamento de painéis e o vigia.

### `sp-fila.py` (CLI)
- argv: `--dry-run`, `--seguinte [--slug S] [--retomar]`, `--parar`, `--gastos`, `--ajuda`, `--max N`, `--ate HH:MM`, `--concorrencia N`, `--orcamento N`, `--max-falhas N` (defeito `MAX_FALHAS_DEFEITO`), `--projeto P`, `--motor herdr|antigo`, `--programa SLUG`, `--abandonar-obsoleta` (no-op), ocultos `--root`, `--estado`, `--relatorios`.
- Subcomandos que traduzem para flags (`sp_fila_nucleo.SUBCOMANDOS`): `run`, `status`, `watch`, `stop` (= `--parar`), `resume`, `gastos` (= `--gastos`).
- Erros: bloco de 5 campos via `_erro(ec, oque, porque, estado, proximo)`; rc≠0 em erro; exceções registadas por `kf_errlog.executar("sp-fila", main)`.
- Ficheiros tocados: estado da fila (`--estado`), relatórios (`--relatorios`), `obsoletas/` (arquivo de filas obsoletas: sem data legível ou arrancada há mais de 60 min, sem SP em Doing nem vigia vivo), pidfile do vigia, SPs (`sp-move`).
- Processos: `sp-move.py`, `sb-worktree.py ensure`, `git`, o vigia (`sp-fila-vigiar.py`, em segundo plano), o CLI `herdr` ou o backend antigo (WezTerm/tmux/background).

### `sp_fila_nucleo.py`
`motor_defeito()` = `herdr` se `shutil.which("herdr")`, senão `antigo`. `retomar(estado, ops, root)` reconcilia com os painéis vivos: re-adota vivos, marca mortos `falhou`, nunca relança worktrees; devolve `{adotados, mortos, vigia}`.

### `sp_fila_paineis.py`
`lancar(alvos, fila, backend, ...)` por alvo: `_ensure` (worktree) → título livre (`titulo_livre`) → painel com o comando do modelo (campo `modelo` do frontmatter resolvido por `modelos.resolve_model`, p.ex. `claude-*`, `openrouter:free:<id>`, `basalt:kf-*`; sem `modelo`, cai no `michi_modelo` de `modelos.json`; quota free ≥95% pára o painel) e `prompt_painel(slug, worktree)` → `sp_move_na_worktree`. `plano_dry_run`/`render_dry_run` imprimem a ordem sem lançar. `_em_master` verifica `git rev-parse --abbrev-ref HEAD` antes de agir.

### `sp_fila_execucao.py`
`seguinte(root, estado_path, rel_dir, run, agora, custo_fn, slug, backend, ...)`: regista fechadas (`_registar_fechadas`, `_done_so_na_worktree`), verifica orçamento (`_verificar_orcamento`, pausa com `_pausar`), lança o seguinte (`_spawn`/`_desfecho`), fecha a fila (`_fim`: relatório em `rel_dir`). Pausa por orçamento retoma-se com `--seguinte --retomar`.

### `sp-fila-vigiar.py` / `sp_fila_vigiar.py`
Ciclo a cada `INTERVALO` = 10 s; lê o estado da fila e o log; emite linhas para `merge`, `seguinte`, `fila terminada` (regex `RE_MERGE`, `RE_SEGUINTE`, `RE_FIM`) e avisos `ATENÇÃO` (bloqueado, falhou) ou `DECISÃO DO UTILIZADOR` (pergunta). Pidfile para `vigia_vivo`.

### Casos de paridade a fixar (antes do porte)
dry-run de uma fila de 3 SPs; `--seguinte` com slug fechado; pausa e retoma por orçamento; fila obsoleta arquivada; `retomar` com painel vivo e morto (`herdr_fake`); rc de `--concorrencia` inválido.

### Por escrever
Valores exatos de stdout/rc de cada caso: gravar com o `.py` atual como oráculo em `core/scripts/fixtures/orquestracao/` no início do porte.

## Grupo hooks: `kaizen_hooks.py` → `kf hooks fire`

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

## Grupo terminal: `kf_term_*` (decisão: fica `python`)

- `kf_term_ls|limpar|arranque|orq` são cola interativa (`input()`, confirmações) sobre `painel_backend`, `sp_painel_estado`, `kaizen_engine` e `kf_nomes`, todos Python (ADR 0001, 0007, 0008). Portar sem essas bibliotecas obrigava a reimplementá-las ou a chamar o Python por processo em cada passo: custo sem ganho.
- Contrato de superfície (a preservar): `ls [--json] [--fila F]`, `limpar|retomar [--apply] [--sim] [--slug S]`, `arranque fila|michi [--slug S] [--programa P] [--sim]`, `orq <acao> [painel] [alvo]`; rc 0 ok, 1 falha de backend/estado, 2 uso.
- Reabrir quando `painel_backend` tiver porte Rust (SP próprio); até lá `KF_RS` não tem entrada para estes.

## Grupo handoff: `handoff*.py` (decisão: fica `python`)

- `handoff.py` (CLI `write|consume|launch|enviar`), `handoff_resume.py` (hook de retoma) e `handoff_spawn.py` (`spawn` de SPs em painéis) importam `loop_estado` (ADR 0008, caminho quente), `kaizen_engine`, `modelos`, `sp_progresso`, `painel_backend`, `sp_leitura`, `kf_nomes` e `sp_fila_estado`: bibliotecas Python.
- `handoff_pane.py` é biblioteca sem CLI (`send_*`, `check_prompt`, `read_screen`, `wait_idle`, deteção de backend): só tem consumidores Python; sem consumidor Rust não há paridade `.py` vs `kf` a provar (regra do `herdr_ops`).
- Só `handoff_spawn` poderia usar `kf-orq::herdr` já portado; reabrir quando `painel_backend` e `sp_fila_estado` forem consumidos pelo Rust. Superfície a preservar: ficheiro de handoff em `knowledge/`, prompt de continuação, `/clear` no painel, rc 0/1.

## Grupo fila (execução) e factory (decisão: ficam `python`)

- A lógica pura da fila já é Rust (`kf sp-fila plano|limite|relatorio|estado-migrar`, `docs/sp-fila-contrato.md`). `sp_fila_execucao|paineis|vigiar|nucleo` e `sp-fila.py` orquestram painéis, git e ficheiros através de `painel_backend`, `sp_painel_estado`, `sp_vigia`, `kaizen_engine`, `kf_git`, `kf_orcamento`, `herdr_ops` (Python); portar exige primeiro `painel_backend`/`sp_vigia` (ADR 0001, 0003).
- `kf_factory.py` (611 linhas): ADR 0004, fica em Python.
- Candidatos reais a porte (dependências pequenas): `kf_release.py` (só `run_hidden`: git/gh por processo), `sp-resume.py` (`kf_erros`, `sp_disco`, `sp_journal`) e, com mais pontes, `sp-fechar.py`.

## `kf_release.py` → `kf release` (`kf-orq/src/release.rs`)

- argv: `plan [--repo D] [--data AAAA-MM-DD]` · `prepare [--repo D] [--gate CMD]... [--data D] [--base B]` · `publish [--repo D] [--base B] --confirmo`; uso inválido rc 2.
- git/gh por processo (`git -C <repo>`, `gh pr create` com cwd = repo); gates com split estilo shlex (posix), sem shell.
- stdout igual ao `.py` (versão, secção do CHANGELOG, prova dos gates, URL do PR); rc 0 ok, 1 gate vermelho, 2 nada a lançar, 3 sem `--confirmo`, 4 recusado, 5 git/gh falhou.
- Ficheiros tocados: `package.json` (primeira ocorrência de `"version"`), `CHANGELOG.md`; ramo `agent/release-x-y-z`; tag `vX.Y.Z` só em `publish`.
- Paridade: `core/scripts/test_orq_release_paridade.py` (repos git reais em tmp, origem bare, `gh` falso): 15 casos.

## `sp-resume.py` e `sp-fechar.py` (decisão: ficam `python`)

- `sp-resume.py` (297 linhas): além de `kf_erros`/`sp_disco`/`sp_journal`, usa `sp_painel_estado` (pausa por quota/rede) e `sp-preflight.py` (pré-voo, carregado por `sp_carregar`); `--restart` e `--lock` mexem em estado partilhado com o resto do michi (Python).
- `sp-fechar.py` (486 linhas): `painel_backend`, `kaizen_engine`, `kf_ligados`, `wt_redirect`, `sp_fila_estado`, `sp_painel_estado`; fecha painéis e grava estado da fila.
- Régua «só portar o que não depende de bibliotecas Python»: nenhum cumpre sem reimplementar ou chamar o Python por processo em cada passo (ADR 0001, 0007, 0008). Reabrir quando `painel_backend` e `sp_painel_estado` tiverem porte Rust.
- Superfície a preservar: `sp-resume [<slug>] [--from F] [--restart [--sim]] [--lock|--unlock]`, rc 0/1/2 (EC-029, EC-016/017, EC-046); `sp-fechar <slug>`.
