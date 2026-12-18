"use strict";
const fs = require("fs");
const path = require("path");

// padrões que nunca podem chegar ao repo público
const PATTERNS = [
  { name: "bruno", re: /bruno/i },
  { name: "heimdall", re: /heimdall/i },
  { name: "windows-user-path", re: /C:[\\/]+Users[\\/]/i },
  { name: "wikilink", re: /\[\[[^\][,"]+\]\]/ },
  { name: "verbose-guard", re: /verbose-guard/i },
  // `@` primeiro: sem o filtro, o início `[A-Za-z0-9._%+-]+` torna-se quadrático em linhas longas (JSON numa só linha)
  { name: "email", re: /(?<![A-Za-z0-9._%+-])[A-Za-z0-9._%+-]+@[A-Za-z0-9-]+(\.[A-Za-z0-9-]+)*\.[A-Za-z]{2,}/ },
  { name: "token", re: /\b(sk-[A-Za-z0-9_-]{16,}|gh[pousr]_[A-Za-z0-9]{20,}|AKIA[0-9A-Z]{16}|xox[baprs]-[A-Za-z0-9-]{10,}|AIza[0-9A-Za-z_-]{30,})/ },
  { name: "private-key", re: /-----BEGIN [A-Z ]*PRIVATE KEY-----/ },
];
const TOML_TABLE = /^\s*\[\[[A-Za-z0-9_.-]+\]\]\s*$/;
const SKIP_DIRS = new Set([".git", "node_modules", "target", "coverage"]);
// o próprio auditor e o seu teste contêm os padrões por definição; health/ e links_check.rs testam wikilinks por definição; setup_git_author.rs contém por definição o nome/email do dono (e um email falso nos testes); Cargo.lock usa [[package]] (TOML); os golden de kf auditar contêm de propósito segredos e wikilinks falsos que o detetor tem de achar; as fixtures de paridade do errlog contêm tokens falsos para testar a redação (no repo em core/scripts/...; no sandbox e2e o init remapeia core/scripts -> scripts/); templates/mod.rs gera docs com `@AGENTS.md` (sintaxe de import do Claude Code) que o regex de email apanha por definição
const SKIP_FILES = new Set(["LICENSE", "bin/audit.js", "docs/privacy-audit.md", "core/hooks/guard-branch.js", "core/hooks/lib.js", "core/hooks/worktree-guard.js", "tests/hooks/test_worktree_guard.py", "tests/hooks/worktree-excecoes.json", "tests/audit.test.js", "rust/Cargo.lock", "rust/kf-vault/src/cmd/amata_session.rs", "rust/kf-vault/src/cmd/health/mod.rs", "rust/kf-vault/src/cmd/health/checks.rs", "rust/kf-vault/src/cmd/health/fix.rs", "rust/kf-vault/src/cmd/links_check.rs", "rust/kf-vault/src/cmd/setup_git_author.rs", "rust/kf-quality/tests/fixtures/auditar/checks_py.json", "rust/kf-quality/tests/fixtures/auditar/vault_links.json", "core/scripts/fixtures/bibliotecas/errlog/contexto/entrada.json", "core/scripts/fixtures/bibliotecas/errlog/tokens-mensagem/entrada.json", "scripts/fixtures/bibliotecas/errlog/contexto/entrada.json", "scripts/fixtures/bibliotecas/errlog/tokens-mensagem/entrada.json", "rust/kf-projdocs/src/templates/mod.rs"]);

function audit(root) {
  const hits = [];
  (function walk(dir) {
    for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, e.name);
      if (e.name === ".git") continue; // diretoria, ou ficheiro "gitdir:" numa worktree
      if (e.isDirectory() || (e.isSymbolicLink() && fs.statSync(p).isDirectory())) {
        if (!SKIP_DIRS.has(e.name)) walk(p);
        continue;
      }
      const rel = path.relative(root, p).replace(/\\/g, "/");
      if (SKIP_FILES.has(rel)) continue;
      const buf = fs.readFileSync(p);
      if (buf.includes(0)) continue;
      buf.toString("utf8").split(/\r?\n/).forEach((line, i) => {
        const tomlTable = rel.endsWith(".toml") && TOML_TABLE.test(line);
        for (const { name, re } of PATTERNS) if (!(tomlTable && name === "wikilink") && re.test(line)) hits.push({ file: rel, line: i + 1, pattern: name });
      });
    }
  })(root);
  return hits;
}

module.exports = { audit, PATTERNS };
