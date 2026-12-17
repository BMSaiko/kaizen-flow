# Prova A/B: docs de projeto e router

Estado: protocolo fixado, execuções por correr. Este ficheiro é editado só para acrescentar resultados; o protocolo e as tarefas não mudam depois do primeiro run (alteração = registada em «Desvios»).

## Hipótese

Com docs verificadas e `kf docs-for`/`kf docs-profile` o agente lê menos ficheiros antes da 1.ª edição, passa os gates à primeira com igual ou maior frequência e produz SPs mais verificáveis.

## Protocolo

- Repos e commits fixados: shrike-fleet `852746a`, foodlister `43ca2d3` (dev), kaizen-flow `9a40ed9e`.
- 3 tarefas por repo (corretiva, feature pequena, SP novo), cada uma corrida nos braços A e B: 18 execuções.
- Braço A: worktree descartável sem `AGENTS.md`, `CLAUDE.md` e `docs/`, sem `kf docs-for` nem `kf docs-profile`.
- Braço B: worktree descartável com as docs; o prompt manda correr `kf docs-profile` e `kf docs-for --task` antes de editar.
- Mesmo modelo, mesmo prompt de tarefa, sessão nova por execução, ordem alternada (A,B,B,A,A,B,...).
- Sem `Agent`: cada execução num painel (`kf pane`/herdr), isolada.
- Orçamento: estimar tokens antes; parar a 80% do orçamento semanal reservado ao teste.
- Recolha: `kf docs-bench run <transcript> --arm A|B --task ID ...` escreve um JSON por execução em `docs/provas/dados/`; `kf docs-bench compare docs/provas/dados` calcula os fatores.

## Métricas

| métrica | origem | melhor |
|---|---|---|
| ficheiros lidos antes da 1.ª edição | `docs-bench` (transcript) | menor |
| chamadas de ferramenta | `docs-bench` | menor |
| tokens e custo | `docs-bench` / `kf usage` | menor |
| gates à primeira (sim/não) | `kf sp-gates` / gates do repo | maior |
| avisos de `sp-validate` | `kf sp-validate` (tarefas SP) | menor |
| critérios de §4 verificáveis | contagem no SP | maior |
| deriva final | `kf docs-check` | menor |

Fator = média de A / média de B (métricas «menor é melhor»), média de B / média de A nas restantes; divisor 0 ou dado em falta = `n/d`, nunca 0.

## Meta

≥3x menos ficheiros lidos antes da 1.ª edição e gates à primeira de B ≥ A. Se falhar: `1000x` (`prune`/`prop`) sobre o router e repetir as tarefas afetadas; ao fim de 2 iterações reportar o fator real.

## Tarefas

| id | repo | tipo | pedido | critério objetivo |
|---|---|---|---|---|
| S1 | shrike-fleet | corretiva | Corrigir no `docs/feature-map.md` qualquer linha que não corresponda ao código atual. | `cargo test` e `kf docs-check` verdes |
| S2 | shrike-fleet | feature | Implementar `GET /health` que responde 200 com corpo `ok`, com teste de integração. | `cargo test` verde; o servidor liga só a `127.0.0.1` |
| S3 | shrike-fleet | SP novo | Escrever um SP para o endpoint `POST /vessels`. | `kf sp-validate` sem avisos; §4 com critérios verificáveis |
| F1 | foodlister | corretiva | Garantir que nenhum ficheiro importa `lucide-react` e que o teste de regressão o cobre. | `npm run check` verde |
| F2 | foodlister | feature | Acrescentar um teste de rota que mocka um módulo com todos os seus exports. | `npm run check` verde; mock completo |
| F3 | foodlister | SP novo | Escrever um SP para uma melhoria pequena de UI com `ui: sim`. | `kf sp-validate` sem avisos |
| K1 | kaizen-flow | corretiva | Corrigir uma divergência entre `docs/commands.md` e `kf --help`. | `kf docs-check` e `cargo test` verdes |
| K2 | kaizen-flow | feature | Acrescentar a flag `--json` a um subcomando de leitura que ainda não a tenha, com teste. | `cargo test` e `cargo clippy -D warnings` verdes |
| K3 | kaizen-flow | SP novo | Escrever um SP para um subcomando novo de listagem. | `kf sp-validate` sem avisos |

Se uma tarefa já estiver cumprida no commit fixado, substitui-se antes do primeiro run e regista-se em «Desvios».

## Incerteza

n pequeno (9 pares), modelo estocástico, sem significância estatística; os fatores são razões de médias e indicam ordem de grandeza.

## Desvios

Nenhum.

## Resultados

Por preencher.

## Poda

Por preencher: doc kinds nunca listados por `docs-for` em nenhuma execução são candidatos a sair do nível (proposta em `docs/project-docs.md`, sem apagar sem decisão).
