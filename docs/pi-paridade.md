# Paridade kaizen-flow no pi

Matriz de fluxos do kaizen-flow × harness (claude vs pi). Estado: `ok`, `parcial`, `falta`.

| Fluxo | claude | pi | Causa / evidência |
|---|---|---|---|
| `michi` | ok | parcial | pi tem skill `michi`; hooks `Stop`/`SessionStart` não correm no pi (sem `ask-guard`, `context-guard`); `michi --auto` testa OK |
| painéis paralelos | ok | parcial | Painéis por SP abertos por `kf sp-handoff --spawn` (`handoff_spawn.rs`) sobre os backends de `painel_backend.py` (estado no módulo `panel_state` de `kf-sp`); falta integração nativa de painel WezTerm/tmux |
| `kaizen-sync` | ok | falta | O script `kaizen-sync` não vem neste repo (usa `git` e `rsync`); sem prova no pi |
| `commit` | ok | ok | `kf auto-commit` recusa (rc 1) fora do ramo certo sem hooks (`kf guard check`); os hooks são só segunda linha |
| `pr` | ok | ok | `kf pr-fechar` recusa fora do ramo certo sem hooks (`kf guard check`) |
| `release` | ok | ok | `kf release` recusa fora do ramo certo sem hooks (`kf guard check`) |
| `resume` | ok | parcial | Retoma a frio provada com pi simulado (`rust/kf/tests/null_harness.rs`: `kf handoff --consume` + `kf sp-journal estado`); sem prova num pi real |
| `hooks` | ok | ok | `kf-hooks.ts` liga `PreToolUse`, `PostToolUse`, `Stop`, `SessionStart` e `PreCompact` aos `settings.json`; ficam de fora os hooks de `AskUserQuestion` e de painel; `tests/pi-kf-hooks.test.js` + prova no pi com modelo free |
| `handoff` | ok | ok | `kf handoff --agent pi` envia `/new` + prompt; modelo mantido via `kf-context.ts` |
| `modelos` | ok | ok | `modelos.resolve_model` suporta `openrouter:free:<id>`, `basalt:kf-*`; `pi_cmd` devolve `["pi","--provider",p,"--model",m]` |
| `context-guard` | ok | parcial | Extensão `kf-context.ts` mede contexto com `kf context-guard --tokens N --local`: handoff obrigatório a `pi.handoff` (115k), aviso a `pi.aviso` (90k), limite `pi.contexto_efetivo` (125k); não bloqueia fim de turno |

Verificada por `kf parity --matrix docs/pi-paridade.md`: nenhum fluxo pode estar em `falta` por causa de hooks.

## Legenda
- **ok**: fluxo completo, testes verdes, sem regressões conhecidas
- **parcial**: corre mas com lacunas documentadas (ex.: hooks em falta)
- **falta**: não testado ou não implementado no pi

## Próximos passos
1. Adicionar fixtures JSON em `core/scripts/fixtures/parity/` para cada fluxo
2. Testes de integração Python vs Rust (`kf-parity`) verdes para todos os fluxos
3. Documentar lacunas de hooks como SPs filhos em `sp/TODO/`
4. Atualizar esta matriz após cada SP