# michi — Document Lifecycle

Movido de `SKILL.md`; texto integral.

## Document Lifecycle Management

DR/DP/SP vivem em `knowledge/projects/{{agentSlug}}/<project>/{dr,dp,sp}/{TODO,Doing,Done}/` e movem-se TODO → Doing → Done. O campo `status`/`updated` do frontmatter acompanha a pasta. O arranque do michi move o SP para Doing em `master` (commit + push) antes de criar a worktree: passo obrigatório (`sp-move.py --start` no checkout principal), para que os SPs em Doing sejam visíveis em `master`.

SP (scripts em `scripts/`, correr com `python -I`):
- `sp-list.py [--project P] [--status todo|doing] [--all]` — listar SPs pendentes.
- `sp-move.py [--project P] <slug> doing` — ao iniciar a execução; `done` ao concluir.
- `sp-validate.py <ficheiro...>` — validar o contrato das 8 secções.
- `sp-new.py --project P --slug S --priority P2` — criar SP vazio em `sp/TODO`.

DR/DP: `doc-move.py <dr|dp> <slug> todo|doing|done` e `doc-list.py <dr|dp> [--all]` (acrescentam `status`/`updated` se faltarem).

| Evento | Ação |
|--------|------|
| DR/DP start | `doc-move.py <tipo> <slug> doing` |
| DR/DP complete | `doc-move.py <tipo> <slug> done` |
| SP execution start | `sp-move.py <slug> doing` |
| SP complete | `sp-move.py <slug> done` |

`/michi status` = `sp-list.py --all` + `doc-list.py dr` + `doc-list.py dp`; mostrar as pastas `Doing` com a hora da última modificação para destacar trabalho parado.

## Fecho

`sp-fechar.py <slug>` faz gates + context-budget + `done` + `COMMIT_*.md` (bloqueia se o diff altera scripts do motor se `kf_link.py --check` listar pendentes ou o clone do kaizen-flow estiver sujo; a fonte de verdade é o clone, o vault liga-o com `kf_link.py --apply`), antes com `## Prova de done`. Linha `PRÓXIMO FILHO`/`ÚLTIMO FILHO` no output: manual = `AskUserQuestion` «abrir o próximo?»/«fechar a mãe?»; auto = `--next` e fechar a mãe sozinho, sempre numa worktree (`kf sb-worktree ensure <mãe>` → `sp-move done` → commit → `merge`; nunca no checkout principal; fechar antes do `clean` do filho ou numa worktree nova).
