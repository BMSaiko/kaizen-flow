# kaizen-flow on pi

[pi](https://github.com/badlogic/pi-mono) is the harness for local models (Basalt/LM Studio). kaizen-flow works on it through two extensions: `kf-context.ts` (context, handoff, model) and `kf-hooks.ts` (the Claude Code hooks, bridged).

**Paridade completa**: [`docs/pi-paridade.md`](pi-paridade.md) — inventário fluxo × claude × pi × estado × causa.

## What works

| Piece | On pi |
|---|---|
| Handoff between sessions | `kf handoff --launch <file> --agent pi` sends `/new` (pi has no `/clear`) and the continuation prompt to the same pane (herdr, tmux). `--dry-run` prints the commands. |
| Model kept across `/new` | The `kf-context.ts` extension restores the last model you picked; without it, a model switched mid-session (`ctrl+p`, `/model`) falls back to pi's default. |
| Context warning | The extension measures context at the end of each turn with `kf context-guard --tokens N --local [--handoff]`: the limit is `local_limits.context` (262144 for kz-basalt), `--handoff` steers the model into the handoff at `local_limits.handoff` (200000; without it 72.5 % of the limit); there are no warnings, only the mandatory handoff. A failing `kf` is reported once and disables the warning for the session. |
| Hooks | `kf-hooks.ts` reads `~/.claude/settings.json` and the project's `.claude/settings.json` and runs the real hook commands with the Claude JSON payload: `PreToolUse` on `tool_call` (rc 2 or a JSON `deny` blocks the call), `PostToolUse` on `tool_result` (output is appended to the result, rc 2 marks it as an error), `Stop` on `agent_before_settle` (rc 2 continues the turn with `stop_hook_active`, at most 3 rounds per prompt), `SessionStart` (output becomes a notification) and `PreCompact`. pi tools map to the Claude names (`bash`→`Bash`, `read`→`Read`, `write`→`Write`, `edit`→`Edit`, `grep`→`Grep`, `find`/`ls`→`Glob`) so the matchers apply unchanged. `KF_PI_HOOKS_LOG=<file>` traces every hook call with its rc. |
| Skills | `pi --skill <folder>` (for example `.claude/skills/michi`). |
| SP state ops (`sp-move`, `sp-estado`, `sp-gates`, `sp-preflight`) | OK — só ficheiros + `git` + hooks (`kf hooks`) |
| Modelos / perfis (`kf modelos`, `.claude/modelos.json`) | OK — perfil `pi` com `provider: kz-basalt`, `KF_PI_PROVIDER`/`KF_PI_MODEL` override |
| Extensão pi (`kf-context.ts`) | OK — mede contexto, handoff a `local_limits.handoff` (200k), sem avisos, limite `local_limits.context` (262k), restaura modelo |
| Testes de paridade | `cargo test -p kf-vault handoff` e `cargo test -p kf-modelos` PASS |

## What does not work

- Hooks that only make sense in Claude Code are skipped by the bridge: `ask-guard`, `ask-timeout`, `ask-loop-block` (pi has no `AskUserQuestion`), `kf-painel-hook`, `pane-state.js`, the herdr hooks and `context-guard` (covered by `kf-context.ts`). The context warning does not block the end of a turn.
- `/clear`: on pi it is sent to the model as a message and clears nothing.
- **Painéis paralelos (`painel_backend`, `herdr`)**: pi não tem multiplexador; `herdr` só existe em Claude Code.
- **Painéis interativos (`sp-autor`, `sp-list` seletor)**: requerem `AskUserQuestion` modal + painel dedicado.
- **Reviewer (`kf sp-revisor`)**: runs as a `claude -p` process, so it needs the `claude` CLI logged in even when the SP runs on pi.
- **Hooks de painel (`kf kf-painel-hook` Stop/Notification/UserPromptSubmit)**: herdr não existe em pi.
- **`handoff_pane.py` (escrita via tmux)**: substituído pelo envio de `kf handoff`/`kf sp-handoff`, que corre em pi; só os painéis interativos de Claude Code ficam de fora.
- **`ask-guard.py` / `kf tab-title` (hooks Stop/SessionStart)**: não correm em pi.
- **`kf context-guard` bloqueante**: em pi só avisa e faz steer do handoff, não bloqueia fim de turno.

## Profile

`.claude/modelos.json`, `pi` section:

```json
"pi": { "provider": "kz-basalt", "papeis": { "michi-exec": "kz-Qwen4-35B-A3B-vision-tensor-int8-262k" } },
"local_limits": { "context": 262144, "handoff": 200000 }
```

`local_limits` holds the context limits of the local models, shared by pi and by Claude Code pointed at a local server. A Claude Code session is local when it runs with `KF_LOCAL=1`: the `kf context-guard` hook then asks for the handoff at `local_limits.handoff` instead of the cloud limit, and warns only if `local_limits.warn` is set. Without a readable config it hands off at 200000. The old keys `pi.contexto_efetivo`, `pi.handoff` and `pi.aviso` still work when `local_limits` is absent.

`kf sp-handoff --spawn` still opens a cloud `claude`; `--launch` reuses the pane and stays local.

`KF_PI_PROVIDER` and `KF_PI_MODEL` override the profile. Without a profile, `kf handoff --agent pi` fails with "perfil do pi em falta" (it never falls back to pi's default model). `modelos.pi_cmd(data)` returns `["pi","--provider",p,"--model",m]`.

**Modelo de teste atual**: `openrouter:free:nvidia/nemotron-3-ultra-550b-a55b` (via `KF_PI_MODEL` ou `pi.papeis.michi-exec`).

## Install the extension

```sh
pi -e <project>/pi/extensions/kf-context.ts -e <project>/pi/extensions/kf-hooks.ts --provider kz-basalt --model kz-Qwen4-35B-A3B-vision-tensor-int8-262k
```

`kf init` installs it in the project's `pi/extensions/`. The extension shells out to `kf context-guard` on `PATH` (override the binary with `KF_BIN`), so any copy works: `pi -e <file>` or a copy into `~/.pi/agent/extensions/` (the install is a copy, not a symlink).

## Verify

```sh
cargo test -p kf-vault handoff
cargo test -p kf-modelos
npm test
cargo test -p kf-core -p kf-sp -p kf-modelos -p kf-orq  # no workspace rust/
```

Manual proof (herdr): `pi --provider kz-basalt --model kz-Qwen4-35B-A3B-vision-tensor-int8-262k`, `ctrl+p` to another model, run `kf handoff --launch <f> --agent pi`; the chosen model stays, the prompt is consumed and the file deleted.

## sp-loop tick on both harnesses

`kf sp-loop check` is the only tick. Claude Code runs it as the `Stop` hook in `.claude/settings.json`. pi runs the same command through `kf-hooks.ts` on `agent_before_settle`: while the loop has pending SPs it exits with rc 2 and the instruction to run the next SP, so the turn continues without a user prompt (at most 3 continuation rounds per prompt, reset on every user input). No pi-specific loop code exists; `KF_HARNESS=pi` is set for the hook. Check with `KF_PI_HOOKS_LOG=<file> pi -e <project>/pi/extensions/kf-hooks.ts -p ...` and look for `Stop - rc=2 :: kf sp-loop check`.

## Lacunas conhecidas (para corrigir)

| Lacuna | Tipo | Próxima ação |
|---|---|---|
| painéis paralelos | Grande | SP filho: jobs sequenciais + `kf handoff --launch` em série |
| `sp-autor` (painel interativo) | Grande | SP filho: versão CLI `--cli` com prompts texto |
| Hooks `Stop`/`SessionStart`/`PreToolUse` nativos | feito | `kf-hooks.ts` (testes `tests/pi-kf-hooks.test.js`) |
| `ask-guard` (bloquear fim de turno sem `AskUserQuestion`) | Pequena | TDD: extensão pi verifica `state` do SP antes de deixar turno acabar |
| `context-guard` bloqueante | Pequena | TDD: extensão pi retorna erro se >100% (pi permite?) |
| `kf-painel-hook` → sem herdr | Média | SP filho: estado do painel em ficheiro JSON; pi extension lê/escreve |
| `kf tab-title` | Trivial | TDD: renomear tab via herdr se disponível, senão ignorar |
