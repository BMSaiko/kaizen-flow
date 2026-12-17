# Paridade kaizen-flow no pi

Matriz de fluxos do kaizen-flow × harness (claude vs pi). Estado: `ok`, `parcial`, `falta`.

| Fluxo | claude | pi | Causa / evidência |
|---|---|---|---|
| `michi` | ok | parcial | pi tem skill `michi`; hooks `Stop`/`SessionStart` não correm no pi (sem `ask-guard`, `context-guard`); `michi --auto` testa OK |
| painéis paralelos | ok | parcial | Painéis por SP abertos por `kf sp-handoff --spawn` (`handoff_spawn.rs`) sobre os backends de `painel_backend.py` (estado no módulo `painel_estado` de `kf-sp`); falta integração nativa de painel WezTerm/tmux |
| `kaizen-sync` | ok | falta | Script `kaizen-sync` usa `git` e `rsync`; corre no pi mas sem hooks de validação |
| `commit` | ok | falta | `kf auto-commit` corre; hooks `PreToolUse` (guards) não correm no pi |
| `pr` | ok | falta | `kf pr-fechar`/`kf pr-corpo` correm; sem hooks de validação |
| `release` | ok | falta | `kf release` corre; sem hooks de validação |
| `resume` | ok | falta | `kf sp-handoff --spawn`/`kf handoff` correm; `Stop` hook não corre |
| `hooks` | ok | ok | `kf-hooks.ts` liga `PreToolUse`, `PostToolUse`, `Stop`, `SessionStart` e `PreCompact` aos `settings.json`; ficam de fora os hooks de `AskUserQuestion` e de painel; `tests/pi-kf-hooks.test.js` + prova no pi com modelo free |
| `handoff` | ok | ok | `kf handoff --agent pi` envia `/new` + prompt; modelo mantido via `kf-context.ts` |
| `modelos` | ok | ok | `modelos.resolve_model` suporta `openrouter:free:<id>`, `basalt:kf-*`; `pi_cmd` devolve `["pi","--provider",p,"--model",m]` |
| `context-guard` | ok | parcial | Extensão `kf-context.ts` mede contexto com `kf context-guard --tokens N --local`: handoff obrigatório a `pi.handoff` (115k), aviso a `pi.aviso` (90k), limite `pi.contexto_efetivo` (125k); não bloqueia fim de turno |

## Legenda
- **ok**: fluxo completo, testes verdes, sem regressões conhecidas
- **parcial**: corre mas com lacunas documentadas (ex.: hooks em falta)
- **falta**: não testado ou não implementado no pi

## Próximos passos
1. Adicionar fixtures JSON em `core/scripts/fixtures/parity/` para cada fluxo
2. Testes de integração Python vs Rust (`kf-parity`) verdes para todos os fluxos
3. Documentar lacunas de hooks como SPs filhos em `sp/TODO/`
4. Atualizar esta matriz após cada SP