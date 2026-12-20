"use strict";
// Sandbox dos testes e2e: tmpdir com espaço e acento, HOME isolado, sem painel real, `kaizen init` pronto.
const fs = require("fs");
const os = require("os");
const path = require("path");
const { spawn, spawnSync } = require("child_process");

const ROOT = path.join(__dirname, "..", "..");
const BIN = path.join(ROOT, "bin", "kaizen.js");
const { findBinary } = require("../../bin/kf-dispatch.js");
const kfBinario = () => {
  const bin = findBinary();
  if (!bin) throw new Error("falta o binário kf (cargo build --release --manifest-path rust/Cargo.toml ou KF_BIN)");
  return bin;
};
const PY = process.env.KAIZEN_PYTHON || (process.platform === "win32" ? "python" : "python3");
// Verba por chamada: trava anti-bloqueio, não orçamento de desempenho. O trabalho real é na ordem das centenas
// de ms (UC-020: 2 `git` + arranque do Python = 163 ms medidos), mas no CI do Windows com `node --test` em
// paralelo e `pytest -n auto` por cima, o arranque de um filho passou dos 30 s originais (run 46209576336).
const TIMEOUT = 60_000;

// corre o CLI sem variáveis de painel herdadas (herdr, WezTerm, tmux)
const kaizen = (args, opts = {}) => spawnSync(process.execPath, [BIN, ...args], { encoding: "utf8", ...opts, env: { ...process.env, HERDR_PANE_ID: "", WEZTERM_PANE: "", TMUX_PANE: "" } });

function envIsolado(dir) {
  const home = path.join(dir, ".home");
  fs.mkdirSync(home, { recursive: true });
  const env = { ...process.env, KF_SP_ROOT: path.join(home, "_sp_root"), HOME: home, USERPROFILE: home, PYTHONIOENCODING: "utf-8",
    GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@t", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@t", KF_BIN: findBinary() || "" };
  for (const k of ["HERDR_PANE_ID", "WEZTERM_PANE", "TMUX_PANE", "TMUX", "WEZTERM_UNIX_SOCKET", "KAIZEN_REPO", "SB_VAULT"]) delete env[k];
  return env;
}

/** `code` (ETIMEDOUT, EBUSY, ...) vem nos erros dos filhos, fora do tipo base do `Error`. */
const codigoErro = (/** @type {Error | undefined} */ e) => (e ? /** @type {NodeJS.ErrnoException} */ (e).code : undefined);

/** Corre um filho no sandbox; `extra` sobrepõe o que for preciso (`timeout`, `stdio`, ...). */
function correr(cmd, args, cwd, env, /** @type {{timeout?: number}} */ extra = {}) {
  const timeout = extra.timeout || TIMEOUT;
  const r = spawnSync(cmd, args, { cwd, env, encoding: "utf8", timeout, ...extra });
  let cabecalho = "";
  // `status === null` = o filho não saiu por si (timeout ou sinal). Sem dizer o quê, o `assert` seguinte
  // só mostrava o `null` e a causa ficava escondida debaixo do erro da limpeza (UC-020, windows-node18).
  if (r.status === null) {
    const motivo = codigoErro(r.error);
    const porque = motivo === "ETIMEDOUT" ? `TIMEOUT ${timeout}ms` : `MORTO ${r.signal || motivo || "sinal desconhecido"}`;
    cabecalho = `${porque}: ${cmd} ${args.join(" ")}\n`;
  }
  const stdout = r.stdout || "", stderr = r.stderr || "";
  return { status: r.status, signal: r.signal, stdout, stderr, out: cabecalho + stdout + stderr };
}

// Transitórios de Windows: um filho morto pelo `timeout` do `correr()` deixa a pasta bloqueada uns segundos.
const TRANSITORIOS = new Set(["EBUSY", "EPERM", "ENOTEMPTY", "EMFILE", "ENFILE"]);
const LIMPAR_TENTATIVAS = 3;

/** Apaga o sandbox; uma limpeza nunca pode falhar um teste nem mascarar a causa da falha dele. */
function limpar(base) {
  for (let n = 1; ; n++) {
    try {
      fs.rmSync(base, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
      return;
    } catch (e) {
      if (!TRANSITORIOS.has(e.code)) throw e; // um erro nosso (caminho, permissões) há de aparecer
      if (n >= LIMPAR_TENTATIVAS) {
        // filho morto pelo `timeout` ainda segura a pasta: avisar e deixar, `bin/run-tests.js` apaga o tmpdir à saída
        console.warn(`aviso: limpar sandbox falhou (${e.code} após ${n} tentativa(s)): ${base}`);
        return;
      }
    }
  }
}

/** Cria o sandbox; `init: false` deixa só o tmpdir com `git init`. */
function sandbox({ init = true, harness = "claude" } = {}) {
  const base = fs.realpathSync(fs.mkdtempSync(path.join(fs.realpathSync(os.tmpdir()), "kaizen e2e ")));
  const dir = path.join(base, "projeto ção");
  fs.mkdirSync(dir);
  const env = envIsolado(base);
  const sb = {
    base, dir, env,
    git: (...a) => correr("git", a, dir, env),
    kz: (...a) => correr("node", [BIN, ...a], dir, env),
    py: (script, ...a) => correr(PY, ["-I", path.join(dir, "scripts", script), ...a], dir, env),
    kf: (...a) => correr(kfBinario(), a, dir, env),
    pyCore: (script, ...a) => correr(PY, ["-I", path.join(ROOT, script), ...a], dir, env),
    escrever: (rel, texto) => { const p = path.join(dir, rel); fs.mkdirSync(path.dirname(p), { recursive: true }); fs.writeFileSync(p, texto); return p; },
    ler: (rel) => fs.readFileSync(path.join(dir, rel), "utf8"),
    existe: (rel) => fs.existsSync(path.join(dir, rel)),
    limpar: () => limpar(base),
  };
  sb.git("init", "-q");
  if (init) {
    const r = sb.kz("init", dir, "--harness", harness);
    if (r.status !== 0) throw new Error(`kaizen init falhou: ${r.out}`);
  }
  return sb;
}

/** Caminho relativo do SP impresso pelo sp-new (linha com `.md`). */
function caminhoSp(sb, saida) {
  const linha = saida.split(/\r?\n/).find((l) => l.trim().endsWith(".md"));
  if (!linha) throw new Error(`sp-new sem caminho: ${saida}`);
  return path.relative(sb.dir, linha.trim());
}

/** Preenche as 8 secções, `gates:` e `## Decisões` para o sp-validate dar rc 0. */
function preencherSp(sb, rel) {
  let t = sb.ler(rel).replace(/\r\n/g, "\n");
  t = t.replace(/^---\n([\s\S]*?)\n---\n/, (m, fm) => `---\n${fm}\ngates:\n  - cmd: node --version\n---\n`);
  t = t.replace(/(## \d\.[^\n]*\n)\n+(?=## |$)/g, "$1Texto de teste.\n\n");
  t = t.trimEnd() + "\n\n## Decisões\n- Decisão de teste.\n";
  fs.writeFileSync(path.join(sb.dir, rel), t);
}

/** Mata um processo filho (Windows: taskkill da árvore; resto: SIGKILL). */
function matar(child) {
  if (process.platform === "win32") spawnSync(path.join(process.env.SystemRoot || "C:\\Windows", "System32", "taskkill.exe"), ["/pid", String(child.pid), "/T", "/F"]);
  else child.kill("SIGKILL");
}

/** Lança `python -c código` em segundo plano e espera pela linha `pronto` no stdout. */
function lancarPy(sb, codigo) {
  const child = spawn(PY, ["-c", codigo], { cwd: sb.dir, env: sb.env, stdio: ["ignore", "pipe", "pipe"] });
  return new Promise((res, rej) => {
    let buf = "";
    const t = setTimeout(() => { matar(child); rej(new Error(`TIMEOUT ${TIMEOUT}ms: processo filho não ficou pronto`)); }, TIMEOUT);
    child.stdout.on("data", (d) => { buf += d; if (buf.includes("pronto")) { clearTimeout(t); res(child); } });
    child.on("exit", (c) => { clearTimeout(t); rej(new Error(`filho saiu cedo rc ${c}: ${buf}`)); });
  });
}

function esperarSaida(child) {
  return new Promise((res) => { if (child.exitCode !== null || child.signalCode) res(undefined); else child.on("exit", () => res(undefined)); });
}

module.exports = { ROOT, BIN, kaizen, TIMEOUT, sandbox, caminhoSp, preencherSp, matar, lancarPy, esperarSaida, correr };
