#!/usr/bin/env python3
"""Corre os gates declarados no frontmatter de um SP, por ordem, e pára no primeiro vermelho.

Só lê o campo `gates:` do frontmatter (nunca o corpo do SP). Formato:
  gates:
    - cmd: python -I scripts/test_sp_list.py
      cwd: .          # opcional, defeito = diretório de trabalho atual
      timeout: 300    # opcional, segundos, defeito 300
      inputs: a/*.py, b.md   # opcional, globs (relativos a cwd): sem mudança desde a última corrida verde, o gate é saltado
RC 0 = todos verdes (ou SP sem gates); 1 = gate vermelho/timeout; 2 = gate inválido ou proibido (nada corre).

Uso:
  python -I scripts/sp-gates.py <caminho.md>          # incremental: salta gates verdes com inputs iguais
  python -I scripts/sp-gates.py <caminho.md> --full   # corre todos (o fecho, sp-fechar.py, usa sempre isto)
  python -I scripts/sp-gates.py <caminho.md> --repo R  # junta o perfil `qualidade` de R/kaizen.config.json (bloqueantes e consultivos)
  python -I scripts/sp-gates.py --perfil <repo>       # bloco `qualidade` sugerido para o tipo de repo (colar em kaizen.config.json)
  python -I scripts/sp-gates.py --sugerir <repo>      # gates por tipo de repo (Node, Python, Tauri, vault), bloco `gates:` pronto
  python -I scripts/sp-gates.py --testes <repo> --sp <SP>  # fase de testes: corre `test.cmd` de <repo>/kaizen.config.json,
                                                       # regista `## Testes` no SP; rc 0 verde, 1 vermelho, 2 proibido,
                                                       # 3 sem test.cmd (perguntar ao user), 4 limite de tentativas
Ordem da fase 5: gates -> auditar (rapido/normal) -> ciclo (michi/references/michi-gates.md).
SP `ui: sim` com `--repo`: junta `ds-lint` (bloqueante) e `ds-verify` (bloqueante com Playwright no repo, senão consultivo).
Perfil `qualidade`: gates `bloqueantes` juntam-se aos do SP (sem duplicar) e travam; `consultivos` correm no fim, só registam.
rc: 0 gates verdes (consultivos à parte), 1 gate bloqueante falhou, 2 erro de uso ou gates inválidos
"""
import argparse
import hashlib
import json
import re
import shutil
import subprocess
from pathlib import Path as _P
import sys as _s
_s.path.insert(0, str(_P(__file__).resolve().parent))
from painel_backend import run_hidden  # noqa: E402
import sys
import time
from pathlib import Path

import kaizen_config  # noqa: E402
import kaizen_engine  # noqa: E402
import contextlib

DEFAULT_TIMEOUT = 300
RC_SEM_COMANDO = 3  # fase de testes sem `test.cmd` na config
RC_LIMITE = 4  # fase de testes: max_tentativas atingido com `gate-falha` em parar_se
TESTES_HEADING = "## Testes"
HERE_REPO = Path(__file__).resolve().parent.parent
CACHE_PATH = Path(__file__).resolve().parent.parent / ".sp-gates-cache.json"
FORBIDDEN = (
    (re.compile(r"(?<![\w-])--force(?![\w-])|\bgit\s+push\b.*\s-f\b"), "--force"),
    (re.compile(r"\bgit\s+reset\s+--hard\b"), "git reset --hard"),
    (re.compile(r"\bgit\s+clean\b.*\s-\w*f"), "git clean -f"),
    (re.compile(r"\bgit\s+add\s+(-A\b|--all\b|\.(\s|$))"), "git add -A/."),
    (re.compile(r"\.env(\.|\b)|\.(key|pem|p12|pfx)\b|\bid_rsa|\bsecrets?\.|\.secrets"), "leitura de segredos"),
)


def sp_roots(slug, repo=None):
    """Raízes onde procurar o SP `slug`: a worktree do slug primeiro (o SP pode só existir lá), depois `repo`."""
    repo = Path(repo or HERE_REPO)
    roots = []
    try:
        wt_mod = kaizen_engine.load("sb-worktree")
        wt = wt_mod._find(wt_mod.agent.main_root(repo), wt_mod.name_of(slug))
        if wt:
            roots.append(Path(wt))
    except Exception:  # sem git/worktree: cai para `repo`
        pass
    roots.append(repo)
    return roots


def resolve_sp(arg, roots=None):
    """(caminho do SP, raiz) para um caminho .md existente ou um slug; (None, None) se não existe."""
    p = Path(arg)
    if p.suffix == ".md" or p.exists():
        return (p, None) if p.exists() else (None, None)
    sp_list = kaizen_engine.load("sp-list")
    for root in (roots if roots is not None else sp_roots(arg)):
        for sp in sp_list.collect(sp_list.default_root(root), include_done=True):
            if sp.slug == arg:
                return sp.path, Path(root)
    return None, None


def detect_gates(repo):
    """Comandos de gate sugeridos para o tipo de repo em `repo` (lista de `cmd`, por ordem)."""
    r = Path(repo)
    if (r / "scripts" / "test-fast.py").exists() and (r / "scripts" / "context-budget.py").exists():
        return ["python -I scripts/context-budget.py", "python -I scripts/test-fast.py"]
    cmds = []
    if (r / "src-tauri" / "Cargo.toml").exists():
        cmds.append("cargo check --manifest-path src-tauri/Cargo.toml")
    if (r / "package.json").exists():
        try:
            scripts = json.loads((r / "package.json").read_text(encoding="utf-8")).get("scripts", {})
        except (OSError, ValueError):
            scripts = {}
        cmds += [f"npm run {n}" for n in ("lint", "typecheck", "build") if n in scripts]
        if (r / "tsconfig.json").exists() and "typecheck" not in scripts:
            cmds.append("npx tsc --noEmit --strict")
        if "test" in scripts:
            cmds.append("npm test")
    if (r / "pyproject.toml").exists() or (r / "pytest.ini").exists() or (r / "setup.cfg").exists():
        if (r / "ruff.toml").exists() or (r / ".ruff.toml").exists():
            cmds.append("python -m ruff check .")
        if (r / "mypy.ini").exists():
            cmds.append("python -m mypy .")
        cmds.append("python -m pytest -q")
    return cmds


def suggestion(repo):
    """Bloco `gates:` de frontmatter para o repo, ou texto vazio se o tipo é desconhecido."""
    cmds = detect_gates(repo)
    if not cmds:
        return ""
    return "gates:\n" + "\n".join(f"  - cmd: {c}\n    timeout: 300" for c in cmds)


def perfil_sugerido(repo):
    """Bloco JSON `qualidade` com os gates do tipo de repo como bloqueantes e o ratchet/cobertura de diff se existirem."""
    r = Path(repo)
    bloq = detect_gates(repo)
    if (r / "quality-baseline.json").exists() and (r / "core" / "scripts" / "quality-ratchet.py").exists():
        bloq.append("python core/scripts/quality-ratchet.py --repo .")
    return json.dumps({"qualidade": {"bloqueantes": bloq, "consultivos": []}}, indent=2, ensure_ascii=False)


def sp_ui(text):
    """True se o frontmatter do SP tem `ui: sim` (o corpo nunca conta)."""
    return any(re.match(r"^ui:\s*sim\s*$", ln, re.I) for ln in kaizen_engine.frontmatter_lines(text))


def _browser_disponivel(repo):
    return bool(shutil.which("node")) and (Path(repo) / "node_modules" / "playwright").is_dir()


def gates_ui(repo):
    """Gates de design de um SP `ui: sim`: `ds-lint` bloqueante; `ds-verify` bloqueante com Playwright no repo, senão consultivo."""
    aqui = Path(__file__).resolve().parent
    py = f'"{sys.executable}"'
    verify = f'{py} -I "{aqui / "ds-verify.py"}" --dir .'
    import kf_ponte
    return [(f'"{kf_ponte.kf_bin() or "kf"}" ds-lint --dir .', "bloqueante"),
            (verify, "bloqueante" if _browser_disponivel(repo) else "consultivo")]


def juntar_perfil(gates, perfil, repo, ui=False):
    """Gates do SP (bloqueantes) + `perfil` do repo, sem duplicar: um comando já no SP fica como está.

    Bloqueantes do perfil vêm antes dos consultivos; cada gate ganha `modo`. Com `ui` (SP `ui: sim`) juntam-se os gates
    de design (`gates_ui`). Sem perfil nem ui devolve `gates` intactos.
    """
    out = [{**g, "modo": "bloqueante"} for g in gates]
    if not perfil and not ui:
        return out
    vistos = {g["cmd"].strip() for g in gates}
    extra = [(c, "bloqueante") for c in (perfil or {}).get("bloqueantes", [])]
    extra += gates_ui(repo) if ui else []
    extra += [(c, "consultivo") for c in (perfil or {}).get("consultivos", [])]
    for cmd, modo in sorted(extra, key=lambda t: t[1] != "bloqueante"):
        if cmd not in vistos:
            vistos.add(cmd)
            out.append({"cmd": cmd, "cwd": str(repo), "timeout": DEFAULT_TIMEOUT, "inputs": [],
                        "timeout_declarado": False, "modo": modo})
    return out


def forbidden(cmd):
    """Devolve o nome da proibição em que `cmd` cai, ou None."""
    for rx, name in FORBIDDEN:
        if rx.search(cmd):
            return name
    return None


def parse_gates(text):
    gates, in_gates, current = [], False, None
    for line in kaizen_engine.frontmatter_lines(text):
        if re.match(r"^gates:\s*$", line):
            in_gates = True
            continue
        if not in_gates:
            continue
        if line and not line[0].isspace():
            break
        m = re.match(r"^\s*-\s*cmd:\s*(.*?)\s*$", line)
        if m:
            current = {"cmd": m.group(1), "cwd": ".", "timeout": DEFAULT_TIMEOUT, "inputs": [], "timeout_declarado": False}
            gates.append(current)
            continue
        m = re.match(r"^\s+(cwd|timeout|inputs):\s*(.*?)\s*$", line)
        if m and current is not None:
            if m.group(1) == "timeout":
                current["timeout"] = int(m.group(2))
                current["timeout_declarado"] = True
            elif m.group(1) == "inputs":
                current["inputs"] = [x.strip().strip("'\"") for x in m.group(2).split(",") if x.strip()]
            else:
                current["cwd"] = m.group(2).strip("'\"")
    return gates


def problems(gates):
    found, seen = [], set()
    for i, g in enumerate(gates, 1):
        cmd = g["cmd"].strip()
        if not cmd:
            found.append(f"gate {i}: comando vazio")
            continue
        if cmd in seen:
            found.append(f"gate {i}: comando duplicado '{cmd}'")
        seen.add(cmd)
        bad = forbidden(cmd)
        if bad:
            found.append(f"gate {i}: comando proibido ({bad}): {cmd}")
    return found


SUITE_COMPLETA = re.compile(r"\bpytest\s+scripts\b(?!/)")


def avisos(gates):
    """Avisos (não bloqueiam): gate de suite completa sem `timeout:` declarado usa o defeito e arrisca falso vermelho (rc 124)."""
    return [f"aviso: gate {i} parece suite completa sem `timeout:` (defeito {DEFAULT_TIMEOUT} s): declarar `timeout:` no SP ({g['cmd'].strip()})"
            for i, g in enumerate(gates, 1)
            if SUITE_COMPLETA.search(g["cmd"]) and not g.get("timeout_declarado")]


def input_hash(g):
    """Hash do comando + conteúdo dos ficheiros que casam com `inputs`; None se não há inputs."""
    if not g.get("inputs"):
        return None
    base = Path(g["cwd"])
    h = hashlib.sha256(g["cmd"].encode("utf-8"))
    files = sorted({p for pat in g["inputs"] for p in base.glob(pat) if p.is_file()})
    for p in files:
        h.update(str(p.relative_to(base)).encode("utf-8"))
        h.update(p.read_bytes())
    return h.hexdigest()


def _load_cache(path):
    try:
        return json.loads(Path(path).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}


def run(gates, cache_path=None):
    """Corre por ordem; pára no primeiro rc≠0 ou timeout. Devolve os resultados corridos.

    Com `cache_path`, um gate com `inputs` cujo hash coincide com a última corrida verde é saltado
    (resultado com `cached`). Sem `cache_path` corre sempre tudo.
    """
    cache = _load_cache(cache_path) if cache_path else {}
    results = []
    for g in gates:
        digest = input_hash(g) if cache_path else None
        key = f"{Path(g['cwd']).resolve()}::{g['cmd']}"
        if digest and cache.get(key) == digest:
            results.append({"cmd": g["cmd"], "rc": 0, "timeout": False, "secs": 0, "tail": "", "cached": True,
                            "modo": g.get("modo", "bloqueante")})
            continue
        start = time.monotonic()
        timed_out = False
        try:
            proc = run_hidden(g["cmd"], shell=True, cwd=g["cwd"], capture_output=True, text=True,
                                  encoding="utf-8", errors="replace", timeout=g["timeout"])
            rc, out = proc.returncode, (proc.stdout or "") + (proc.stderr or "")
        except subprocess.TimeoutExpired as exc:
            rc, timed_out = 124, True
            out = (exc.stdout.decode("utf-8", "replace") if isinstance(exc.stdout, bytes) else exc.stdout) or ""
        results.append({"cmd": g["cmd"], "rc": rc, "timeout": timed_out,
                        "secs": round(time.monotonic() - start, 1),
                        "tail": "\n".join(out.strip().splitlines()[-10:])})
        if digest:
            if rc == 0:
                cache[key] = digest
            else:
                cache.pop(key, None)
        results[-1]["modo"] = g.get("modo", "bloqueante")
        if rc != 0 and results[-1]["modo"] == "bloqueante":
            break
    if cache_path:
        with contextlib.suppress(OSError):
            Path(cache_path).write_text(json.dumps(cache, indent=1), encoding="utf-8")
    return results


def summary(results):
    lines = []
    for r in results:
        flag = " TIMEOUT" if r["timeout"] else ""
        when = "cache" if r.get("cached") else f"{r['secs']} s"
        modo = " [consultivo]" if r.get("modo") == "consultivo" else ""
        lines.append(f"- `{r['cmd']}`{modo} rc={r['rc']}{flag} ({when})")
        if r["tail"]:
            lines += [f"    {t}" for t in r["tail"].splitlines()]
    return "\n".join(lines)


def table(results, total):
    """Tabela final `# | comando | RC | estado`; gates não corridos (após um vermelho) ficam «não correu»."""
    rows = ["| # | comando | RC | estado |", "|---|---|---|---|"]
    for i, r in enumerate(results, 1):
        state = "TIMEOUT" if r["timeout"] else ("cache" if r.get("cached") else ("verde" if r["rc"] == 0 else "VERMELHO"))
        if r.get("modo") == "consultivo":
            state = "consultivo " + ("verde" if state in ("verde", "cache") else "aviso")
        rows.append(f"| {i} | `{r['cmd']}` | {r['rc']} | {state} |")
    rows += [f"| {i} | — | — | não correu |" for i in range(len(results) + 1, total + 1)]
    return "\n".join(rows)


def test_cmd(repo):
    """`test.cmd` de `<repo>/kaizen.config.json`; None se falta, é ilegível ou está vazio."""
    try:
        cfg = json.loads((Path(repo) / "kaizen.config.json").read_text(encoding="utf-8-sig"))
    except (OSError, ValueError):
        return None
    sec = cfg.get("test") if isinstance(cfg, dict) else None
    cmd = sec.get("cmd") if isinstance(sec, dict) else None
    return cmd.strip() if isinstance(cmd, str) and cmd.strip() else None


def fase_testes(repo, timeout=DEFAULT_TIMEOUT):
    """Fase de testes: corre o `test.cmd` da config do projeto-alvo, em `repo`, como gate.

    Devolve (rc, resultados): 0 verde; 1 vermelho/timeout; 2 comando proibido (nada corre);
    RC_SEM_COMANDO sem `test.cmd` (nada corre). Só corre comandos vindos da config, nunca de argumentos.
    """
    cmd = test_cmd(repo)
    if cmd is None:
        return RC_SEM_COMANDO, []
    if forbidden(cmd):
        return 2, []
    results = run([{"cmd": cmd, "cwd": str(repo), "timeout": timeout, "inputs": []}])
    return (0 if results[0]["rc"] == 0 else 1), results


def tentativas(text):
    """Falhas seguidas registadas na secção `## Testes` desde o último verde."""
    n = 0
    for m in re.finditer(r"^- tentativa \d+: .*? rc=(\d+)", text, re.M):
        n = 0 if m.group(1) == "0" else n + 1
    return n


def registar(sp_path, results, aviso=None):
    """Acrescenta uma linha à secção `## Testes` do SP (cria-a se falta; preserva CRLF) e devolve o nº da tentativa.

    Sem resultados, `aviso` fica como linha própria e não conta como tentativa.
    """
    path = Path(sp_path)
    raw = path.read_bytes().decode("utf-8")
    crlf = "\r\n" in raw
    lines = raw.replace("\r\n", "\n").rstrip("\n").split("\n")
    total = sum(1 for ln in lines if ln.startswith("- tentativa "))
    stamp = time.strftime("%Y-%m-%d %H:%M")
    if results:
        r = results[0]
        state = "TIMEOUT" if r["timeout"] else ("verde" if r["rc"] == 0 else "VERMELHO")
        total += 1
        new = f"- tentativa {total}: `{r['cmd']}` rc={r['rc']} {state} ({r['secs']} s) — {stamp}"
    else:
        new = f"- aviso: {aviso or 'testes não correram'} — {stamp}"
    if TESTES_HEADING in lines:
        i = lines.index(TESTES_HEADING) + 1
        while i < len(lines) and not lines[i].startswith("## "):
            i += 1
        while lines[i - 1].strip() == "":
            i -= 1
        lines.insert(i, new)
    else:
        lines += ["", TESTES_HEADING, new]
    path.write_text("\n".join(lines).replace("\n", "\r\n" if crlf else "\n") + ("\r\n" if crlf else "\n"),
                    encoding="utf-8", newline="")
    return total


def deve_parar(sp_path):
    """True se as falhas seguidas atingiram `max_tentativas` e o `parar_se` do SP inclui `gate-falha` (como o DA)."""
    text = Path(sp_path).read_text(encoding="utf-8")
    return kaizen_engine.load("da-stop").decide(sp_path, tentativas(text)) == "parar"


def _main_testes(repo, sp_arg, timeout):
    sp_path = None
    if sp_arg:
        sp_path, _ = resolve_sp(sp_arg)
        if sp_path is None:
            print(f"{sp_arg}: SP não encontrado", file=sys.stderr)
            return 2
        if deve_parar(sp_path):
            print("limite de tentativas atingido (max_tentativas + parar_se: gate-falha): parar e escalar ao user, "
                  "sem correr os testes de novo", file=sys.stderr)
            return RC_LIMITE
    rc, results = fase_testes(repo, timeout)
    if rc == RC_SEM_COMANDO:
        print(f"sem test.cmd em {Path(repo) / 'kaizen.config.json'}: nada correu. Perguntar ao user (AskUserQuestion) "
              "qual o comando de testes e gravá-lo na config, ou correr `kaizen init`", file=sys.stderr)
        if sp_path:
            registar(sp_path, [], aviso="sem test.cmd na config, testes não correram")
        return rc
    if rc == 2:
        print(f"test.cmd proibido ({forbidden(test_cmd(repo))}): nada correu", file=sys.stderr)
        return rc
    print(summary(results))
    print(table(results, 1))
    if sp_path:
        registar(sp_path, results)
    return rc


def _modos_sem_sp(args):
    """Modos que não leem um SP (`--testes`, `--perfil`, `--sugerir`): devolve o rc, ou None se não é um deles."""
    if args.testes:
        return _main_testes(args.testes, args.sp, args.timeout)
    if args.perfil:
        print(perfil_sugerido(args.perfil))
        return 0
    if args.sugerir:
        block = suggestion(args.sugerir)
        print(block or "tipo de repo desconhecido: declarar os gates à mão", file=None if block else sys.stderr)
        return 0 if block else 1
    return None


def main(argv=None):
    ap = argparse.ArgumentParser(description="Corre os gates do frontmatter de um SP")
    ap.add_argument("path", nargs="?")
    ap.add_argument("--sugerir", metavar="REPO", help="imprime o bloco gates: sugerido para o tipo de repo")
    ap.add_argument("--repo", help="repo cujo perfil `qualidade` se junta aos gates do SP (defeito: sem perfil)")
    ap.add_argument("--perfil", metavar="REPO", help="imprime o bloco `qualidade` sugerido para o tipo de repo")
    ap.add_argument("--full", action="store_true", help="ignora a cache: corre todos os gates")
    ap.add_argument("--testes", metavar="REPO", help="fase de testes: corre o test.cmd da config do REPO")
    ap.add_argument("--sp", help="com --testes: SP (caminho ou slug) onde registar a tentativa e ler os limites")
    ap.add_argument("--timeout", type=int, default=DEFAULT_TIMEOUT, help="com --testes: segundos (defeito 300)")
    args = ap.parse_args(argv)
    rc = _modos_sem_sp(args)
    if rc is not None:
        return rc
    if not args.path:
        ap.error("falta o caminho do SP (ou --sugerir REPO)")
    sp_path, _ = resolve_sp(args.path)
    try:
        if sp_path is None:
            raise FileNotFoundError(args.path)
        text = sp_path.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError) as exc:
        print(f"{args.path}: erro de leitura ({exc.__class__.__name__})", file=sys.stderr)
        return 2
    gates = parse_gates(text)
    perfil = kaizen_config.qualidade(args.repo) if args.repo else None
    ui = bool(args.repo) and sp_ui(text)
    if not gates and not perfil and not ui:
        print("sem gates declarados no SP")
        return 0
    gates = juntar_perfil(gates, perfil, args.repo, ui=ui)
    bad = problems(gates)
    if bad:
        print("\n".join(bad), file=sys.stderr)
        return 2
    for aviso in avisos(gates):
        print(aviso, file=sys.stderr)
    results = run(gates, cache_path=None if args.full else CACHE_PATH)
    print(summary(results))
    print(table(results, len(gates)))
    return 0 if sucesso(results, gates) else 1


def sucesso(results, gates):
    """Verde = todos os gates bloqueantes correram e passaram (consultivos vermelhos só avisam)."""
    return len(results) == len(gates) and all(r["rc"] == 0 or r.get("modo") == "consultivo" for r in results)


if __name__ == "__main__":
    sys.path.insert(0, str(__import__("pathlib").Path(__file__).resolve().parent))
    import kf_errlog
    sys.exit(kf_errlog.executar("sp-gates", main))
