---
name: bottlenecks
version: 1.0.0
description: Relatório semanal ou mensal de gargalos a partir das transcrições (tempo por fatia, erros por causa, polls, hooks) e um SP por gargalo acima do limiar, sem duplicar SPs abertos. Usar com «/bottlenecks [--periodo semana|mes]».
---
# bottlenecks

`/bottlenecks [--periodo semana|mes]` (defeito `semana`). Mede, escreve o relatório e abre SPs; nunca corrige nada.

## Passos
1. Datas: `semana` = `--since $(date -d '7 days ago' +%F)`; `mes` = `--since $(date -d '30 days ago' +%F)`; `hoje` = `date +%F`.
2. Medir: `kf bottlenecks --since <D> --json` (tempo de modelo, ferramentas e total, `errors`, `polls`, `hooks`, `approval_patterns`, `tool_calls`) e `kf bottlenecks --since <D>` para a tabela legível.
3. Relatório em `knowledge/infra/reports/bottlenecks/<periodo>-<hoje>.md` (worktree do vault, nunca em `master`) com: tempo por fatia (modelo, ferramentas, espera), top gargalos por impacto, erros por causa, hooks por tempo, e a comparação com o relatório anterior do mesmo período (`Glob` na pasta; sem anterior = «primeiro relatório»).
4. Candidatos: `kf bottlenecks --since <D> --candidates --threshold <N> --date <hoje>`; limiar `N` = 50 na semana, 150 no mês. Cada candidato traz `cause`, `count`, `slug` e `existing`.
5. Para cada candidato com `existing: null`: `kf sp-new --project kaizen-flow --slug <slug> --priority P2 --modo manual --gate "cargo test --manifest-path rust/Cargo.toml" --decisao "gargalo <cause>: <count> ocorrências em <periodo>, ver relatório"`. Com `existing` preenchido: não criar; citar o SP existente no relatório.
6. Fechar o relatório com a lista de SPs criados e dos já existentes; commit no vault pelo fluxo normal.

## Regras
- Duplicados: a deteção é do `kf bottlenecks --candidates` (SPs em `TODO`/`Doing` com prefixo `gargalo-<cause>`); nunca criar à mão sem a correr.
- Só ler transcrições através de `kf bottlenecks`; nunca abrir `.jsonl` à mão.
- Ver `kf bottlenecks --help` para as flags.
