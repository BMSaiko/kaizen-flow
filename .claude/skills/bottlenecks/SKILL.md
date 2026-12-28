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
4. SPs: `kf bottlenecks --since <D> --threshold <N> --date <hoje> --create-sps` (limiar `N` = 50 na semana, 150 no mês); cria um SP por gargalo sem SP aberto e lista os que já existem.
5. Fechar o relatório com a lista de SPs criados e dos já existentes; commit no vault pelo fluxo normal.

## Regras
- Só ler transcrições através de `kf bottlenecks`; nunca abrir `.jsonl` à mão.
- Ver `kf bottlenecks --help` para as flags.
