# Estado dos painéis (hooks Stop/Notification)

Cada SP numa fila tem `<raiz>/<fila>/<slug>.json` (raiz: `~/.claude/sp-fila`, `SP_FILA_ROOT`). Só metadados, nunca texto da conversa.

| Campo | Valor |
|---|---|
| `estado` | `pendente`, `a-correr`, `pergunta`, `bloqueado`, `done`, `falhou` |
| `pergunta` | `null`, `notification` (o harness pediu atenção) ou `stop` (o turno acabou à espera do BMS) |
| `fase` | fase do michi em curso ou `null` |
| `modelo`, `worktree`, `pane`, `inicio`, `fim`, `msg`, `atualizado` | como em `kf sp-estado` |
| `motivo` | legado (sem escritor — era a pausa gravada pelo vigia, removido com a fila, [ADR 0010](adr/0010-remover-factory-orquestracao.md)): `null` ou `EC-016` quota/limite de uso, `EC-014` rede, `EC-056` sessão/login expirado, com a linha do ecrã |
| `retoma_em` | legado: `null` ou hora local ISO em que a pausa acabava; `kf sp-resume` continua a recusar retomas antes dela e `kf sp-estado --listar` mostra `retoma <hora>` |

Ficheiros antigos sem `fase`/`pergunta`/`motivo`/`retoma_em` continuam a ler-se.

Pausa por quota/rede/sessão e «turn parado»: deixaram de ter escritor — eram comportamento do vigia, removido com a fila ([ADR 0010](adr/0010-remover-factory-orquestracao.md)). O que resta do contrato: `kf sp-resume` recusa retomar um SP `bloqueado` com `motivo`+`retoma_em` antes da hora (EC-016/017), `kaizen resume <slug>` retoma-o depois, e `kf sp-resume <slug> --unlock` larga um lock órfão de painel morto. `kf_errors.classificar_falha` continua a produzir a classificação (`ec`, `motivo`, `retoma_em`) para quem a quiser usar.

## Nomes dos painéis

`<SP_FILA_ROOT>/nomes.json` guarda nome→pane (`nome`, `backend`, `pane`, `cwd`, `papel`, `slug`, `criado`), escrita atómica; entradas cujo pane já não está em `backend.listar()` são podadas na leitura e um ficheiro corrompido é recriado com aviso. O campo `nome` do estado de cada SP guarda o nome do seu painel. `kaizen` só se regista para o cwd da raiz do Second Brain (`SB_ROOT`).
## Hook `kf kf-painel-hook`

| Evento | Efeito |
|---|---|
| `UserPromptSubmit` | `a-correr`, `pergunta=null` |
| `Notification` | `pergunta`, `pergunta=notification` |
| `Stop` | `pergunta`, `pergunta=stop`; `done` se o SP já está em `sp/Done` |

O slug vem de `KAIZEN_SLUG` ou do ramo `agent/<slug>` (casa por prefixo, o ramo vem truncado). Sem fila, JSON ilegível ou transição inválida: ignora e sai com 0, nunca bloqueia o painel. A escrita é atómica (crate `kf-disco`, Rust; o `sp_disco.py` foi portado e removido).

- Claude Code: os três hooks são registados à mão em `.claude/settings.json`.
- Outros harness: sem hooks equivalentes verificados; ligar `kf kf-painel-hook` ao evento de fim de turno e de notificação, com o mesmo JSON no stdin (`hook_event_name`), e usar `get-text` do WezTerm só como apoio.

Um SP em Doing sem painel vivo e com `fim` em falta no journal aparece em `kf sp-estado --listar` como `interrompido`, com o comando `kaizen resume <slug>`; o lock por SP (crate `kf-disco`, Rust; `tomar_lock`, heartbeat) recusa um segundo painel e põe lock corrompido em quarentena `.corrupt-<ts>`.

Estado de fase por SP (checkpoint e journal em `.kaizen/estado/`, quarentena `.corrupt-<ts>`): ver «Phase checkpoint and journal» em [error-log.md](error-log.md).
