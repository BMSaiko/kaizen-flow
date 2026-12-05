"use strict";
const { remap } = require("../util");

const GUARD = 'python -I "$CLAUDE_PROJECT_DIR/scripts/context-guard.py"';
const PAINEL = 'if [ -x "${KF_BIN:-$CLAUDE_PROJECT_DIR/rust/target/release/kf}" ]; then exec "${KF_BIN:-$CLAUDE_PROJECT_DIR/rust/target/release/kf}" kf-painel-hook; fi';
const FGUARD = 'if [ -x "${KF_BIN:-$CLAUDE_PROJECT_DIR/rust/target/release/kf}" ] && [ "${KF_RS:-1}" != 0 ] && [ "${KF_RS:-1}" != off ]; then exec "${KF_BIN:-$CLAUDE_PROJECT_DIR/rust/target/release/kf}" guard; fi';
const HOOKS = {
  PreToolUse: [{ matcher: "Bash|Read|Write|Edit|MultiEdit|NotebookEdit", hooks: [{ type: "command", command: FGUARD }] }],
  UserPromptSubmit: [{ hooks: [{ type: "command", command: GUARD }, { type: "command", command: PAINEL }] }],
  Stop: [{ hooks: [{ type: "command", command: PAINEL }] }],
  Notification: [{ hooks: [{ type: "command", command: PAINEL }] }],
  PostToolUse: [
    { hooks: [{ type: "command", command: GUARD }] },
    { matcher: "Write|Edit", hooks: [{ type: "command", command: 'python -I "$CLAUDE_PROJECT_DIR/scripts/sp-validate-hook.py"' }] },
  ],
};

// puro: devolve ficheiros e hooks, não escreve nada
function render(core) {
  return {
    files: remap(core, [["skills/", ".claude/skills/"], ["commands/", ".claude/commands/"], ["scripts/", "scripts/"]]),
    settings: { hooks: HOOKS },
  };
}

module.exports = { render };
