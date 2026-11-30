# Paridade kaizen-flow no pi

Matriz de fluxos do kaizen-flow × harness (claude vs pi). Estado: `ok`, `parcial`, `falta`.

| Fluxo | claude | pi | Causa / evidência |
|---|---|---|---|
| `michi` | ok | parcial | pi tem skill `michi`; hooks `Stop`/`SessionStart` não correm no pi (sem `ask-guard`, `context-guard`); `michi --auto` testa OK |
| painéis paralelos | ok | parcial | Painéis abertos por `handoff_spawn.py` sobre os backends de `painel_backend.py` (estado em `sp_painel_estado.py`); falta integração nativa de painel WezTerm/tmux |
| `kaizen-sync` | ok | falta | Script `kaizen-sync` usa `git` e `rsync`; corre no pi mas sem hooks de validação |
| `commit` | ok | falta | `auto_commit.py` corre; hooks `PreToolUse` (guards) não correm no pi |
| `pr` | ok | falta | `pr_fechar.py`/`pr_corpo.py` correm; sem hooks de validação |
| `release` | ok | falta | `kf_release.py` corre; sem hooks de validação |
| `resume` | ok | falta | `handoff_spawn.py`/`handoff.py` correm; `Stop` hook não corre |
| `hooks` | ok | falta | Hooks `PreToolUse`, `SessionStart`, `Stop` **não existem** no pi; `context-guard.py` só avisos (não bloqueia) |
| `handoff` | ok | ok | `handoff.py --agent pi` envia `/new` + prompt; modelo mantido via `kf-context.ts` |
| `modelos` | ok | ok | `modelos.resolve_model` suporta `openrouter:free:<id>`, `basalt:kf-*`; `pi_cmd` devolve `["pi","--provider",p,"--model",m]` |
| `context-guard` | ok | parcial | Extensão `kf-context.ts` mede contexto e avisa 85%/100%; não bloqueia fim de turno |

## Legenda
- **ok**: fluxo completo, testes verdes, sem regressões conhecidas
- **parcial**: corre mas com lacunas documentadas (ex.: hooks em falta)
- **falta**: não testado ou não implementado no pi

## Próximos passos
1. Adicionar fixtures JSON em `core/scripts/fixtures/parity/` para cada fluxo
2. Testes de integração Python vs Rust (`kf-parity`) verdes para todos os fluxos
3. Documentar lacunas de hooks como SPs filhos em `sp/TODO/`
4. Atualizar esta matriz após cada SP