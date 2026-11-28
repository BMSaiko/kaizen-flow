# kaizen-flow on pi

[pi](https://github.com/badlogic/pi-mono) is the harness for local models (Basalt/LM Studio). kaizen-flow only partly works on it: pi has no Claude Code hooks.

## What works

| Piece | On pi |
|---|---|
| Handoff between sessions | `python -I scripts/handoff.py --launch <file> --agent pi` sends `/new` (pi has no `/clear`) and the continuation prompt to the same pane (herdr, WezTerm, tmux). `--dry-run` prints the commands. |
| Model kept across `/new` | The `kf-context.ts` extension restores the last model you picked; without it, a model switched mid-session (`ctrl+p`, `/model`) falls back to pi's default. |
| Context warning | The extension measures context at the end of each turn and warns at 85 % and 100 % of the effective limit (`pi.contexto_efetivo`, 100000 for Basalt), using `context-guard.py --tokens N --local`. |
| Skills | `pi --skill <folder>` (for example `.claude/skills/michi`). |

## What does not work

- The Claude Code hooks `PreToolUse`, `SessionStart` and `Stop` (file guards, ask-guard, context-guard as a hook): pi does not run them. The context warning is informational and does not block the end of a turn.
- `/clear`: on pi it is sent to the model as a message and clears nothing.
- Local models go through pi only, never through `claude`.

## Profile

`.claude/modelos.json`, `pi` section:

```json
"pi": { "provider": "basalt", "papeis": { "michi-exec": "kf-medio" }, "contexto_efetivo": 100000 }
```

`KF_PI_PROVIDER` and `KF_PI_MODEL` override the profile. Without a profile, `handoff.py --agent pi` fails with "perfil do pi em falta" (it never falls back to pi's default model). `modelos.pi_cmd(data)` returns `["pi","--provider",p,"--model",m]`.

## Install the extension

```sh
pi -e <project>/pi/extensions/kf-context.ts --provider basalt --model kf-medio
```

`kaizen init` installs it in the project's `pi/extensions/`, next to `scripts/`: the extension calls `../../scripts/context-guard.py`, so load it from there (`-e`) or through a symlink, not a loose copy.

## Verify

```sh
python -m pytest core/scripts/test_handoff.py core/scripts/test_modelos.py core/scripts/test_context_guard_pi.py -q
```

Manual proof (herdr): `pi --provider basalt --model kf-medio`, `ctrl+p` to another model, run `handoff.py --launch <f> --agent pi`; the chosen model stays, the prompt is consumed and the file deleted.
