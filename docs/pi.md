# kaizen-flow on pi

[pi](https://github.com/badlogic/pi-mono) is the harness for local models (Basalt/LM Studio). kaizen-flow only partly works on it: pi has no Claude Code hooks.

**Paridade completa**: [`docs/pi-paridade.md`](pi-paridade.md) — inventário fluxo × claude × pi × estado × causa.

## What works

| Piece | On pi |
|---|---|
| Handoff between sessions | `python -I scripts/handoff.py --launch <file> --agent pi` sends `/new` (pi has no `/clear`) and the continuation prompt to the same pane (herdr, WezTerm, tmux). `--dry-run` prints the commands. |
| Model kept across `/new` | The `kf-context.ts` extension restores the last model you picked; without it, a model switched mid-session (`ctrl+p`, `/model`) falls back to pi's default. |
| Context warning | The extension measures context at the end of each turn and warns at 85 % and 100 % of the effective limit (`pi.contexto_efetivo`, 100000 for Basalt), using `context-guard.py --tokens N --local`. |
| Skills | `pi --skill <folder>` (for example `.claude/skills/michi`). |
| SP state ops (`sp-move`, `sp-estado`, `sp-gates`, `sp-preflight`) | OK — só ficheiros + `git` + hooks Python (`kaizen_hooks.py`) |
| Modelos / perfis (`modelos.py`, `.claude/modelos.json`) | OK — perfil `pi` com `provider: basalt`, `KF_PI_PROVIDER`/`KF_PI_MODEL` override |
| Extensão pi (`kf-context.ts`) | OK — mede contexto, avisa 85%/100%, restaura modelo |
| Testes de paridade | `pytest test_modelos.py test_handoff.py test_context_guard_pi.py test_kaizen_hooks.py -q` PASS |

## What does not work

- The Claude Code hooks `PreToolUse`, `SessionStart` and `Stop` (file guards, ask-guard, context-guard as a hook): pi does not run them. The context warning is informational and does not block the end of a turn.
- `/clear`: on pi it is sent to the model as a message and clears nothing.
- Local models go through pi only, never through `claude`.
- **Painéis paralelos (`sp-fila`, `sp_fila_paineis`, `herdr`)**: pi não tem multiplexador; `herdr` só existe em Claude Code.
- **Painéis interativos (`sp-autor`, `sp-revisor`, `sp-list` seletor)**: requerem `AskUserQuestion` modal + painel dedicado.
- **Hooks de painel (`kf_painel_hook.py` Stop/Notification/UserPromptSubmit)**: herdr não existe em pi.
- **`handoff_pane.py` (escrita via WezTerm/tmux)**: pi não tem painéis multiplexados.
- **`ask-guard.py` / `tab-title.py` (hooks Stop/SessionStart)**: não correm em pi.
- **`context-guard.py` bloqueante**: em pi só avisa, não bloqueia fim de turno.

## Profile

`.claude/modelos.json`, `pi` section:

```json
"pi": { "provider": "basalt", "papeis": { "michi-exec": "kf-medio" }, "contexto_efetivo": 100000 }
```

`KF_PI_PROVIDER` and `KF_PI_MODEL` override the profile. Without a profile, `handoff.py --agent pi` fails with "perfil do pi em falta" (it never falls back to pi's default model). `modelos.pi_cmd(data)` returns `["pi","--provider",p,"--model",m]`.

**Modelo de teste atual**: `openrouter:free:nvidia/nemotron-3-ultra-550b-a55b` (via `KF_PI_MODEL` ou `pi.papeis.michi-exec`).

## Install the extension

```sh
pi -e <project>/pi/extensions/kf-context.ts --provider basalt --model kf-medio
```

`kaizen init` installs it in the project's `pi/extensions/`, next to `scripts/`: the extension calls `../../scripts/context-guard.py`, so load it from there (`-e`) or through a symlink, not a loose copy.

## Verify

```sh
python -m pytest core/scripts/test_handoff.py core/scripts/test_modelos.py core/scripts/test_context_guard_pi.py core/scripts/test_kaizen_hooks.py -q
npm test
cargo test -p kf-core -p kf-sp -p kf-modelos -p kf-orq  # no workspace rust/
```

Manual proof (herdr): `pi --provider basalt --model kf-medio`, `ctrl+p` to another model, run `handoff.py --launch <f> --agent pi`; the chosen model stays, the prompt is consumed and the file deleted.

## Lacunas conhecidas (para corrigir)

| Lacuna | Tipo | Próxima ação |
|---|---|---|
| `sp-fila` / painéis paralelos | Grande | SP filho: jobs sequenciais + `handoff --launch` em série |
| `sp-autor` / `sp-revisor` (painéis interativos) | Grande | SP filho: versão CLI `--cli` com prompts texto |
| Hooks `Stop`/`SessionStart`/`PreToolUse` nativos | Média | TDD: wrappers Python que pi extension chama explicitamente |
| `ask-guard` (bloquear fim de turno sem `AskUserQuestion`) | Pequena | TDD: extensão pi verifica `state` do SP antes de deixar turno acabar |
| `context-guard` bloqueante | Pequena | TDD: extensão pi retorna erro se >100% (pi permite?) |
| `kf_painel_hook` → sem herdr | Média | SP filho: estado do painel em ficheiro JSON; pi extension lê/escreve |
| `tab-title.py` | Trivial | TDD: renomear tab via WezTerm CLI se disponível, senão ignorar |
