# Prova A/B: docs de projeto e router

Estado: ronda 1 contaminada (18), ronda 2 parcial (8), ronda 3 corrigida (6 tarefas): leituras 2,04x, tokens 0,89x, meta não atingida. Este ficheiro é editado só para acrescentar resultados; o protocolo e as tarefas não mudam depois do primeiro run (alteração = registada em «Desvios»).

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

Ronda 1 (`dados/`, 18 execuções, 9 pares): fator = média A / média B.

| métrica | média A | média B | fator |
|---|---|---|---|
| ficheiros lidos antes da 1.ª edição | 0.56 | 0.78 | 0.71 |
| chamadas de ferramenta | 26.33 | 32.33 | 0.81 |
| tokens | 515311.67 | 650638.44 | 0.79 |
| gates à primeira (taxa) | 1.00 (n=4) | 1.00 (n=6) | 1.00 |
| custo, avisos sp-validate, critérios, deriva | n/d | n/d | n/d |

Ronda 2 (`dados-r2/`, 4 tarefas, após `docs-for --inline`): ficheiros lidos 9.00 vs 7.25 (1.24), chamadas 0.75, tokens 0.70.

Meta (≥3x menos ficheiros lidos): **não atingida**. Gates B ≥ A: sim, sem poder discriminante (taxa 1.00 nos dois braços). Em ronda 1 o braço B leu e gastou mais que A; a ronda 2 melhora a leitura de ficheiros (1.24) mas não chamadas nem tokens. n pequeno: sem significância.

## Ronda 3 (repo isolado sem histórico, brief inline sem «Read order», esqueleto de SP)

Desvio: a ronda 1 estava contaminada (o braço A lia docs por `git show HEAD:docs/...`) e as tarefas de SP falhavam em ambos os braços (formato desconhecido). Corrigido em `d8c0ece6`; por limite do BMS, 3 tarefas (S1, S2, S3), `dados-r3/`.

| métrica | média A | média B | fator |
|---|---|---|---|
| ficheiros lidos antes da 1.ª edição | 7,33 | 0 | n/d (divisor 0) |
| chamadas de ferramenta | 27,67 | 11,00 | 2,52 |
| tokens | 462167 | 289235 | 1,60 |
| gates à primeira | S1 sim, S2 sim, S3 não | S1 sim, S2 sim, S3 sim | B ≥ A |

Meta de 3x em ficheiros lidos: n/d, mas B leu 0 contra 7,33 de A. Tokens 1,6x e chamadas 2,5x a favor de B; S3 só passa `sp-validate` com B. n=3 pares, sem significância.

### Ronda 3 alargada (6 tarefas: S1, S2, S3, K1, K2, F2; 12 execuções)

| métrica | média A | média B | fator |
|---|---|---|---|
| ficheiros lidos antes da 1.ª edição | 8,67 (n=6) | 4,25 (n=4) | 2,04 |
| chamadas de ferramenta | 29,17 | 25,17 | 1,16 |
| tokens | 487830 | 545323 | 0,89 |
| gates à primeira | 0,83 | 0,83 | 1,00 |

Por tarefa (tokens A / B): S1 373k/166k, S2 551k/487k, S3 462k/214k (A falha `sp-validate`), K1 481k/1047k (B falha o gate), K2 518k/822k, F2 542k/535k.

Leitura: B ganha onde o brief substitui exploração (S1, S3) e perde em kaizen-flow (K1, K2), repo grande onde o brief inline não evita explorar e custa tokens; F2 empata. Meta de 3x em leituras: não atingida (2,04x). Tokens 0,89x: sem ganho global. n pequeno, sem significância.

### Ronda 4 (brief inline com corte a 1500 bytes, só braço B de K1 e K2; `dados-r4/`)

| tarefa | B antes (tokens, gate) | B depois (tokens, gate) | A (tokens) |
|---|---|---|---|
| K1 | 1047392, falha | 773358, passa | 480785 |
| K2 | 821912, passa | 544959, passa | 517900 |

O corte tira 26% a 34% dos tokens de B e recupera o gate de K1. K2 fica a par de A; K1 continua 1,6x acima. Leituras antes da 1.ª edição: B 2 a 3 contra A 7 a 8, por isso o resto do custo vem de chamadas de ferramenta (K1 40 contra 24), não de leitura de ficheiros. n=1 por célula, sem significância.

Decisão sobre uma árvore de ficheiros anotada no `docs-init`: não implementar agora. Ataca leituras, e B já lê menos de metade de A; o custo remanescente está noutro sítio. Fica em backlog, a reabrir só se uma medição mostrar exploração por ficheiros em B.

## Poda

Conclusão provisória: o router e os docs não reduzem ficheiros lidos nem tokens nestas tarefas pequenas; o custo do `docs-profile`/`docs-for` obrigatório domina. Candidatos a poda: doc kinds nunca listados por `docs-for` em nenhuma execução (proposta em `docs/project-docs.md`, sem apagar sem decisão do BMS). Fator real a reportar: 0.71 (ronda 1), 1.24 (ronda 2 parcial).
