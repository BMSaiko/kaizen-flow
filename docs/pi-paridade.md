# kaizen-flow — Paridade pi ↔️ Claude Code

Inventário dos fluxos `core/` × suporte em pi (modelos locais via Basalt/LM Studio) × suporte em Claude Code. Estado: **OK** = funciona igual; **PARCIAL** = funciona com lacuna; **NOK** = não funciona / sem equivalente.

---

## 1. Fluxos de orquestração (michi)

| Fluxo / Comando | Descrição | Claude Code | pi | Causa da diferença |
|---|---|---|---|---|
| `michi` (skill) | Orquestra DR → DP → DA por fase com gates | OK | PARCIAL | Hooks `PreToolUse`/`Stop`/`SessionStart` não correm em pi; context-guard e ask-guard só avisam, não bloqueiam |
| `/michi --auto <SP>` | Execução automática sem `AskUserQuestion` | OK | PARCIAL | Mesmo que acima; `AskUserQuestion` em pi = prompt no terminal, não modal |
| `sp-handoff --launch` | Continuidade entre sessões (handoff) | OK | OK | pi usa `/new` (não `/clear`); extensão `kf-context.ts` mantém modelo |
| `sp-handoff --write` | Escreve progresso no SP, atualiza filho/mãe | OK | OK | Operação só em ficheiros, sem hooks |
| `sp-fila` / `sp_fila_paineis` | Lança SPs em painéis paralelos (herdr/WezTerm/tmux) | OK | NOK | pi não tem multiplexador de painéis; `herdr` só existe em Claude Code |
| `sp-autor` | Painel para autorar SP novo (grill + DR) | OK | NOK | Requer painel interativo + `AskUserQuestion` modal |
| `sp-revisor` | Painel de revisão só-leitura | OK | NOK | Mesmo que acima |
| `sp-fechar` | Gates + commit + merge + cleanup | OK | PARCIAL | `git` funciona; hooks de commit não correm; merge manual |
| `sp-move` | Move SP entre estados (Todo/Doing/Done) | OK | OK | Só ficheiros + hooks `sp.moved` (pre/post) — hooks correm via `kaizen_hooks.py` se configurados |
| `sp-estado` | Lista SPs por estado | OK | OK | Só leitura |
| `sp-preflight` | Verifica worktree, branch, árvore suja | OK | OK | Só leitura + `git` |
| `sp-gates` | Corre `test.cmd` do `kaizen.config.json` | OK | OK | `pytest`/`npm test`/`cargo test` correm igual |
| `sp-new` | Cria SP com 8 secções + validação | OK | PARCIAL | `AskUserQuestion` multiSelect → prompt texto; permissões `commit/push/pr/merge` só em repo com remote |
| `sp-list` | Lista + seletor interativo | OK | PARCIAL | Seletor `AskUserQuestion` → prompt texto |

---

## 2. Hooks (`kaizen_hooks.py`)

| Evento | Quando dispara | Claude Code | pi | Causa |
|---|---|---|---|---|
| `michi.phase.start` | Início de fase (DR/DP/DA) | OK | OK | Disparado por `sp-move` / `sp-gates` via Python, não por hook nativo |
| `michi.phase.end` | Fim de fase | OK | OK | Idem |
| `michi.gate.failed` | Gate falha (teste, lint, preflight) | OK | OK | Idem |
| `michi.commit` | Commit automático (auto_commit.py) | OK | PARCIAL | `auto_commit.py` corre; mas hook `PreToolUse` nativo não existe para guardar ficheiros antes |
| `michi.closed` | SP fechado (Done) | OK | OK | Idem |
| `sp.created` | SP novo criado | OK | OK | Idem |
| `sp.moved` (pre/post) | Mudança de estado SP | OK | OK | Idem |
| `kf_painel_hook` (Stop/Notification/UserPromptSubmit) | Atualiza estado do painel herdr | OK | NOK | herdr não existe em pi; hooks Stop/Notification/UserPromptSubmit não correm em pi |

---

## 3. Handoff / Continuidade

| Componente | Claude Code | pi | Causa |
|---|---|---|---|
| `handoff.py --launch` | OK | OK | pi usa `/new`; extensão `kf-context.ts` restaura modelo |
| `handoff.py --resolve` | OK | OK | Só leitura de ficheiros |
| `handoff.py --consume` | OK | OK | Lê + apaga ficheiro |
| `handoff_pane.py` (escrita no painel) | OK | NOK | Escrita via WezTerm/tmux pane; pi não tem painéis multiplexados |
| `context-guard.py` (hook `Stop`) | OK (bloqueia) | PARCIAL (avisa) | Em pi corre como extensão no fim do turno, não bloqueia |
| `ask-guard.py` (hook `Stop`) | OK (bloqueia) | NOK | Hook `Stop` não corre em pi; peça só do vault (não existe em `core/`) |
| `tab-title.py` (hook `SessionStart`) | OK | NOK | Hook `SessionStart` não corre em pi |

---

## 4. Modelos / Perfis (`modelos.py`, `.claude/modelos.json`)

| Item | Claude Code | pi | Causa |
|---|---|---|---|
| Perfil `pi` em `modelos.json` | OK | OK | `provider: basalt`, `papeis`, `contexto_efetivo` |
| `KF_PI_PROVIDER` / `KF_PI_MODEL` | OK | OK | Override de env |
| `modelos.pi_cmd(data)` → `["pi","--provider",p,"--model",m]` | OK | OK | Comando nativo pi |
| Troca de modelo mid-sessão (`ctrl+p` / `/model`) | OK | PARCIAL | Em pi a extensão `kf-context.ts` tenta restaurar; sem extensão cai no default do pi |

---

## 5. Extensão pi (`pi/extensions/kf-context.ts`)

| Função | Estado | Nota |
|---|---|---|
| Medir contexto fim de turno | OK | Usa `context-guard.py --tokens N --local` |
| Avisar 85% / 100%; a 72,5% pede handoff ao modelo e retoma com `/new` | OK | Só informativo, não bloqueia |
| Restaurar modelo escolhido | OK | Guarda o último modelo em `process.env.KF_PI_LAST_MODEL` (evento `model_select`) e repõe-no em `session_start` |
| Instalação via `kaizen init` | OK | Coloca em `pi/extensions/` ao lado de `scripts/` |

---

## 6. Testes de paridade (gates)

| Teste | Comando | Esperado em pi |
|---|---|---|
| `test_modelos.py` | `python -m pytest core/scripts/test_modelos.py -q` | PASS |
| `test_sp_fila_paineis.py` | `python -m pytest core/scripts/test_sp_fila_paineis.py -q` | SKIP/FAIL (herdr não existe) |
| `test_handoff.py` | `python -m pytest core/scripts/test_handoff.py -q` | PASS |
| `test_context_guard_pi.py` | `python -m pytest core/scripts/test_context_guard_pi.py -q` | PASS |
| `test_kaizen_hooks.py` | `python -m pytest core/scripts/test_kaizen_hooks.py -q` | PASS |
| `test_herdr_ops.py` | `python -m pytest core/scripts/test_herdr_ops.py -q` | SKIP/FAIL |
| `test_kf_painel_hook.py` | `python -m pytest core/scripts/test_kf_painel_hook.py -q` | SKIP/FAIL |
| `npm test` (projeto) | `npm test` | PASS (se não depender de herdr) |
| `cargo test` (rust) | `cargo test` | PASS |

---

## 7. Resumo de lacunas (para corrigir)

| Lacuna | Tipo | Esforço | Próxima ação |
|---|---|---|---|
| `sp-fila` / painéis paralelos | Grande | SP filho | Conceber alternativa pi (jobs sequenciais + `handoff --launch` em série) |
| `sp-autor` / `sp-revisor` (painéis interativos) | Grande | SP filho | Versão CLI sem painel: `sp-autor --cli` com prompts texto |
| Hooks `Stop`/`SessionStart`/`PreToolUse` nativos | Média | TDD | Wrappers Python que pi extension chama explicitamente |
| `ask-guard` (bloquear fim de turno sem `AskUserQuestion`; só no vault, fora do `core/`) | Pequena | TDD | Extensão pi verifica `state` do SP antes de deixar turno acabar |
| `context-guard` bloqueante | Pequena | TDD | Extensão pi retorna erro se >100% (pi permite?) |
| `kf_painel_hook` → sem herdr | Média | SP filho | Estado do painel guardado em ficheiro JSON; pi extension lê/escreve |
| `tab-title.py` | Trivial | TDD | Renomear tab via WezTerm CLI se disponível, senão ignorar |

---

## 8. Decisões de modelo

- **Modelo pi**: `openrouter:free:nvidia/nemotron-3-ultra-550b-a55b` (via `KF_PI_MODEL` ou perfil `pi.papeis.michi-exec`)
- **Worktree**: `kaizen-flow` + vault em worktrees separadas; `master`/`dev` só leitura
- **Chave API**: via `kf-free` (nunca `.env`)
- **Push/PR/merge**: `nunca` (só local; vault faz merge direto para `master`)

---

## 9. Próximos passos (do handoff)

1. ✅ Inventariar fluxos (esta tabela)
2. 📝 Escrever `docs/pi-paridade.md` ← **concluído**
3. ⏳ Correr cada fluxo no pi com `openrouter:free`, registar rc/saída
4. 🔧 Corrigir lacunas pequenas (TDD); grandes → SPs filhos
5. ✅ Gates: `pytest test_modelos.py test_sp_fila_paineis.py -q`, `npm test`, `cargo test`
6. 📝 Atualizar `docs/pi.md` + `COMMIT_*.md`