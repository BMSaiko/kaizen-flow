# kaizen-flow on pi

[pi](https://github.com/badlogic/pi-mono) is the harness for local models (Basalt/LM Studio). kaizen-flow only partly works on it: pi has no Claude Code hooks.

**Paridade completa**: [`docs/pi-paridade.md`](pi-paridade.md) — inventário fluxo × claude × pi × estado × causa.

## What works

| Piece | On pi |
|---|---|
| Handoff between sessions | `kf handoff --launch <file> --agent pi` sends `/new` (pi has no `/clear`) and the continuation prompt to the same pane (herdr, WezTerm, tmux). `--dry-run` prints the commands. |
| Model kept across `/new` | The `kf-context.ts` extension restores the last model you picked; without it, a model switched mid-session (`ctrl+p`, `/model`) falls back to pi's default. |
| Context warning | The extension measures context at the end of each turn with `kf context-guard --tokens N --local [--handoff]`: the limit is `pi.contexto_efetivo` (125000 for kz-basalt), `--handoff` steers the model into the handoff at `pi.handoff` (115000; without it 72.5 % of the limit) and the warning fires at `pi.aviso` (90000; without it `max(80 %, limit − 15000)`). A failing `kf` is reported once and disables the warning for the session. |
| Skills | `pi --skill <folder>` (for example `.claude/skills/michi`). |
| SP state ops (`sp-move`, `sp-estado`, `sp-gates`, `sp-preflight`) | OK — só ficheiros + `git` + hooks (`kf hooks`) |
| Modelos / perfis (`modelos.py`, `.claude/modelos.json`) | OK — perfil `pi` com `provider: basalt`, `KF_PI_PROVIDER`/`KF_PI_MODEL` override |
| Extensão pi (`kf-context.ts`) | OK — mede contexto, handoff a `pi.handoff` (115k), aviso a `pi.aviso` (90k), limite `pi.contexto_efetivo` (125k), restaura modelo |
| Testes de paridade | `cargo test -p kf-vault handoff` e `pytest test_modelos.py -q` PASS |

## What does not work

- The Claude Code hooks `PreToolUse`, `SessionStart` and `Stop` (file guards, ask-guard, context-guard as a hook): pi does not run them. The context warning is informational and does not block the end of a turn.
- `/clear`: on pi it is sent to the model as a message and clears nothing.
- Local models go through pi only, never through `claude`.
- **Painéis paralelos (`painel_backend`, `herdr`)**: pi não tem multiplexador; `herdr` só existe em Claude Code.
- **Painéis interativos (`sp-autor`, `sp-revisor`, `sp-list` seletor)**: requerem `AskUserQuestion` modal + painel dedicado.
- **Hooks de painel (`kf kf-painel-hook` Stop/Notification/UserPromptSubmit)**: herdr não existe em pi.
- **`handoff_pane.py` (escrita via WezTerm/tmux)**: substituído pelo envio de `kf handoff`/`kf sp-handoff`, que corre em pi; só os painéis interativos de Claude Code ficam de fora.
- **`ask-guard.py` / `kf tab-title` (hooks Stop/SessionStart)**: não correm em pi.
- **`kf context-guard` bloqueante**: em pi só avisa e faz steer do handoff, não bloqueia fim de turno.

## Profile

`.claude/modelos.json`, `pi` section:

```json
"pi": { "provider": "basalt", "papeis": { "michi-exec": "kf-medio" }, "contexto_efetivo": 100000 }
```

`KF_PI_PROVIDER` and `KF_PI_MODEL` override the profile. Without a profile, `kf handoff --agent pi` fails with "perfil do pi em falta" (it never falls back to pi's default model). `modelos.pi_cmd(data)` returns `["pi","--provider",p,"--model",m]`.

**Modelo de teste atual**: `openrouter:free:nvidia/nemotron-3-ultra-550b-a55b` (via `KF_PI_MODEL` ou `pi.papeis.michi-exec`).

## Install the extension

```sh
pi -e <project>/pi/extensions/kf-context.ts --provider basalt --model kf-medio
```

`kaizen init` installs it in the project's `pi/extensions/`. The extension shells out to `kf context-guard` on `PATH` (override the binary with `KF_BIN`), so any copy works: `pi -e <file>` or a copy into `~/.pi/agent/extensions/` (the install is a copy, not a symlink).

## Verify

```sh
cargo test -p kf-vault handoff
python -m pytest core/scripts/test_modelos.py -q
npm test
cargo test -p kf-core -p kf-sp -p kf-modelos -p kf-orq  # no workspace rust/
```

Manual proof (herdr): `pi --provider basalt --model kf-medio`, `ctrl+p` to another model, run `kf handoff --launch <f> --agent pi`; the chosen model stays, the prompt is consumed and the file deleted.

## Lacunas conhecidas (para corrigir)

| Lacuna | Tipo | Próxima ação |
|---|---|---|
| painéis paralelos | Grande | SP filho: jobs sequenciais + `kf handoff --launch` em série |
| `sp-autor` / `sp-revisor` (painéis interativos) | Grande | SP filho: versão CLI `--cli` com prompts texto |
| Hooks `Stop`/`SessionStart`/`PreToolUse` nativos | Média | TDD: wrappers Python que pi extension chama explicitamente |
| `ask-guard` (bloquear fim de turno sem `AskUserQuestion`) | Pequena | TDD: extensão pi verifica `state` do SP antes de deixar turno acabar |
| `context-guard` bloqueante | Pequena | TDD: extensão pi retorna erro se >100% (pi permite?) |
| `kf-painel-hook` → sem herdr | Média | SP filho: estado do painel em ficheiro JSON; pi extension lê/escreve |
| `kf tab-title` | Trivial | TDD: renomear tab via WezTerm CLI se disponível, senão ignorar |
