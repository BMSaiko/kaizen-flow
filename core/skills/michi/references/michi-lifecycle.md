# michi — Document Lifecycle

Movido de `SKILL.md`; texto integral.

## Document Lifecycle Management

DR/DP/SP vivem em `knowledge/projects/{{agentSlug}}/<project>/{dr,dp,sp}/{TODO,Doing,Done}/` e movem-se TODO → Doing → Done. O campo `status`/`updated` do frontmatter acompanha a pasta. O arranque do michi move o SP para Doing em `master` (commit + push) antes de criar a worktree: passo obrigatório (`kf sp-move --start` no checkout principal), para que os SPs em Doing sejam visíveis em `master`.

SP (scripts em `scripts/`, correr com `python -I`):
- `kf sp-list [--project P] [--status todo|doing] [--all]` — listar SPs pendentes.
- `kf sp-move [--project P] <slug> doing` — ao iniciar a execução; `done` ao concluir.
- `kf sp-validate <ficheiro...>` — validar o contrato das 8 secções.
- `kf sp-new --project P --slug S --priority P2` — criar SP vazio em TODO (pasta central).

DR/DP: `kf doc-move <dr|dp> <slug> todo|doing|done` e `kf doc-list <dr|dp> [--all]` (acrescentam `status`/`updated` se faltarem).

| Evento | Ação |
|--------|------|
| DR/DP start | `kf doc-move <tipo> <slug> doing` |
| DR/DP complete | `kf doc-move <tipo> <slug> done` |
| SP execution start | `kf sp-move <slug> doing` |
| SP complete | `kf sp-move <slug> done` |

`/michi status` = `kf sp-list --all` + `kf doc-list dr` + `kf doc-list dp`; mostrar as pastas `Doing` com a hora da última modificação para destacar trabalho parado.

## Fecho

`kf sp-fechar <slug>` faz gates + context-budget + `done` + `COMMIT_*.md` (bloqueia se o diff altera scripts do motor se `kf link --check` listar pendentes ou o clone do kaizen-flow estiver sujo; a fonte de verdade é o clone, o vault liga-o com `kf link --apply`), antes com `## Prova de done`. Linha `PRÓXIMO FILHO`/`ÚLTIMO FILHO` no output: manual = `kf perguntar` «abrir o próximo?»/«fechar a mãe?»; auto = `--next` e fechar a mãe sozinho, sempre numa worktree (`kf sb-worktree ensure <mãe>` → `sp-move done` → commit → `merge`; nunca no checkout principal; fechar antes do `clean` do filho ou numa worktree nova).

Antes de fechar (ou de o pedir ao {{userName}}): correr `kf sp-fechar <slug> --check`, confirmar à parte o diretório e o CI do main, e reportar todas as faltas numa só mensagem.
