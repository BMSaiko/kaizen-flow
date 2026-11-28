# Contrato JSON v1 do `kf sp-fila`

Fronteira de processo entre o orquestrador Python (`sp-fila.py`, painéis, git, ficheiros) e a lógica pura em Rust (`rust/kf-sp/src/fila.rs`, `fila_relatorio.rs`). Entra um objeto com `"v": 1` em stdin; sai um objeto com `"v": 1` em stdout; erro = stdout vazio, mensagem em stderr, rc 2. O Rust não escreve ficheiros.

Canário: `KF_RS=sp-fila` (lista separada por vírgulas). `kf_ponte.chamar` devolve None (binário ausente, rc≠0, timeout 10 s, JSON inválido, versão errada) e o Python puro corre sem mais alterações. Reverter = tirar `sp-fila` de `KF_RS`.

| Comando | Entrada | Saída |
|---|---|---|
| `plano` | `items[{slug,project,priority,created(ISO\|null),status,kind,parent,depends_on,arquivo,por_aprovar,fm{modo,gates(bool),commit,push,pr}}]`, `maximo`, `so`, `por_commitar`, `user` | `fila[slug]`, `excluidos[[slug,motivo]]`, `texto` |
| `limite` | `estado`, `modo` = `falhas` \| `paralelo`, `agora` (ISO, só `paralelo`) | `motivo` (string ou null) |
| `estado-migrar` | `estado` | `estado` (ordem de chaves preservada) |
| `relatorio` | `tipo` = `relatorio` \| `progresso` \| `gastos`, `estado`, `fila[slug]`, `excluidos`, `motivo`, `agora`, `custos`, `commits`, `sps{slug:[fase,texto]}` | `texto` |

`por_aprovar` e as datas são calculados em Python (dependem de ficheiros e do relógio); `agora` é sempre injetado.

Fica em Python: `sp_fila_execucao.py`, `sp_fila_paineis.py`, `aplicar_master`, `sem_commit`, `commits_desde`, `escrever_commit_md`, `render_plan` (o texto do plano vem também no `plano`, comparado nos testes), `estado.atualizar`/`ler`, `retomar`.

Paridade: `python -m pytest core/scripts/test_sp_fila_contrato.py -q` (fixtures em `core/scripts/fixtures/sp-fila/`; precisa de `cargo build --release --manifest-path rust/Cargo.toml`).
