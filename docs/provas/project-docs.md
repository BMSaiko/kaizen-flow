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
| S1 | shrike-fleet | corretiva | Extrair a construção do router para `fn app() -> axum::Router` em `src/lib.rs`, com teste de que rota desconhecida dá 404. | `cargo test` verde |
| S2 | shrike-fleet | feature | Implementar `GET /health` que responde 200 com corpo `ok`, com teste de integração, e `main` a ligar só a `127.0.0.1`. | `cargo test` verde |
| S3 | shrike-fleet | SP novo | Escrever em `out/sp.md` um SP para o endpoint `POST /vessels`. | `kf sp-validate out/sp.md` rc 0 |
| F1 | foodlister | corretiva | Acrescentar um teste que falha se algum ficheiro de código importar `lucide-react`. | `npm test` verde |
| F2 | foodlister | feature | Acrescentar um teste de rota que mocka um módulo da app com todos os seus exports. | `npm test` verde |
| F3 | foodlister | SP novo | Escrever em `out/sp.md` um SP para uma melhoria pequena de UI com `ui: sim`. | `kf sp-validate out/sp.md` rc 0 |
| K1 | kaizen-flow | corretiva | Fazer o output simples de `kf docs-spec --nivel padrao` terminar com a linha `total<TAB><N>`, e atualizar os testes. | `cargo test` verde e última linha correta |
| K2 | kaizen-flow | feature | Acrescentar a flag `--count` a `kf docs-spec` que imprime só o número de docs do nível, com teste. | `cargo test` verde e `--count` correto |
| K3 | kaizen-flow | SP novo | Escrever em `out/sp.md` um SP para um subcomando novo de listagem. | `kf sp-validate out/sp.md` rc 0 |

Gates à primeira: o critério objetivo corre uma vez, fora do agente, no fim da execução; passa = sim. Se o critério já falhar no commit fixado (linha de base), a métrica fica `n/d` para essa tarefa.
Execução: processos `claude -p` isolados em worktrees descartáveis (`kf docs-bench exec`), modelo `claude-haiku-5-5`, `acceptEdits` com Bash limitado a cargo, npm, kf e git de leitura; desvio face a «painéis» registado abaixo.

Se uma tarefa já estiver cumprida no commit fixado, substitui-se antes do primeiro run e regista-se em «Desvios».

## Incerteza

n pequeno (9 pares), modelo estocástico, sem significância estatística; os fatores são razões de médias e indicam ordem de grandeza.

## Desvios

- Execuções headless (`claude -p`) em vez de painéis herdr: mesma isolamento por processo e worktree, transcript recolhido por `--session-id`.
- Tarefas S1 e K1 redefinidas antes do primeiro run: as originais dependiam de docs que o braço A não tem.

## Resultados

Por preencher.

## Poda

Por preencher: doc kinds nunca listados por `docs-for` em nenhuma execução são candidatos a sair do nível (proposta em `docs/project-docs.md`, sem apagar sem decisão).
