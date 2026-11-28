"use strict";

const MARKER = "<!-- kaizen-flow -->";

// mapeia o núcleo para destinos: prefixo de origem -> prefixo de destino;
// a config em .claude/ (modelos.json, lida pelos scripts) vai sempre para .claude/ do projeto;
// pi/ (extensões do pi) vai sempre para pi/ do projeto, ao lado de scripts/ (a extensão chama ../../scripts/)
function remap(core, map) {
  const files = [];
  for (const f of core) {
    for (const [from, to] of [...map, [".claude/", ".claude/"], ["pi/", "pi/"]]) {
      if (f.rel.startsWith(from)) {
        files.push({ path: to + f.rel.slice(from.length), data: f.data });
        break;
      }
    }
  }
  return files;
}

function skillNames(core) {
  return [...new Set(core.filter((f) => /^skills\/[^/]+\/SKILL\.md$/.test(f.rel)).map((f) => f.rel.split("/")[1]))];
}

// bloco de AGENTS.md acrescentado (nunca substituído); o marcador torna a operação idempotente
function agentsBlock(core, skillsDir, commandsDir) {
  const lines = [MARKER, "## Kaizen flow", "", "Workflow: SP (super prompt = user story) + michi (improvement cycle).", "", "Skills (read the SKILL.md before using one):"];
  for (const n of skillNames(core)) lines.push(`- \`${skillsDir}/${n}/SKILL.md\``);
  lines.push("", `Command prompts live in \`${commandsDir}/\`. Helper scripts live in \`scripts/\` (run with \`python -I\`).`,
    "", "No context hook in this harness: when the context gets long, run `python -I scripts/sp-handoff.py --launch <sp.md> --harness <claude|codex>` (uses tmux/WezTerm if present, otherwise copies the resume prompt).", MARKER, "");
  return lines.join("\n");
}

// adapter que só difere nas pastas de destino e se anuncia por um bloco em AGENTS.md
function agentsAdapter(skillsDir, commandsDir) {
  return {
    render: (core) => ({
      files: remap(core, [["skills/", `${skillsDir}/`], ["commands/", `${commandsDir}/`], ["scripts/", "scripts/"]]),
      agents: agentsBlock(core, skillsDir, commandsDir),
    }),
  };
}

module.exports = { MARKER, remap, agentsBlock, agentsAdapter };
