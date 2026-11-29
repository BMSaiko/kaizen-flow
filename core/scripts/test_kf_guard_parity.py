"""Paridade `kf_guard.py` vs `kf guard`: hook PreToolUse (stdin JSON) e `diff`; rc, stderr e log, com `gh` falso no PATH."""
import json
import os
import re
import stat
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
PY = [sys.executable, "-I", str(HERE / "kf_guard.py")]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def B(cmd):
    return {"tool_name": "Bash", "tool_input": {"command": cmd}}


def F(tool, caminho, chave="file_path"):
    return {"tool_name": tool, "tool_input": {chave: caminho}}


# nome: (payload JSON | None=lixo, env extra)
HOOK = {
    "01-force-push": (B("git push --force origin x"), {}),
    "02-force-curto": (B("git push -fu origin x"), {}),
    "03-push-mais": (B("git push origin +main"), {}),
    "04-push-tags": (B("git push --tags"), {}),
    "05-push-normal": (B("git push origin feat"), {}),
    "06-tag-criar": (B("git tag v1.0.0"), {}),
    "07-tag-listar": (B("git tag -l"), {}),
    "08-git-c-push": (B("git -C /x -c a=b push -f"), {}),
    "09-admin": (B("gh pr merge 3 --admin"), {}),
    "10-merge-ci-vermelho": (B("gh pr merge 3 --squash"), {"GH": "falha"}),
    "11-merge-ci-verde": (B("gh pr merge 3 --squash"), {"GH": "verde"}),
    "12-merge-ci-vazio": (B("gh pr merge 3"), {"GH": "vazio"}),
    "13-release-create": (B("gh release create v1"), {}),
    "14-cat-env": (B("cat .env"), {}),
    "15-cat-env-flag": (B("cat -n .env.local"), {}),
    "16-grep-chave": (B("grep x /a/b/id_rsa.pub"), {}),
    "17-cat-normal": (B("cat README.md"), {}),
    "18-npm-publish": (B("npm publish"), {}),
    "19-pnpm-run": (B("pnpm run publish"), {}),
    "20-encadeado": (B("echo a && git push -f"), {}),
    "21-aspas": (B("echo 'git push -f' && ls"), {}),
    "22-aspas-abertas": (B("echo 'x && git push --force"), {}),
    "23-barra-final": (B("echo a\\"), {}),
    "24-caminho-comando": (B("/usr/bin/cat .env"), {}),
    "25-ponto-source": (B(". ./.env"), {}),
    "26-pipe": (B("ls | git tag v2"), {}),
    "27-vazio": (B(""), {}),
    "28-write-segredo": (F("Write", "/x/.env"), {}),
    "29-read-segredo": (F("Read", "a/secrets.json"), {}),
    "30-write-fora": (F("Write", "/etc/passwd"), {}),
    "31-write-dentro": (F("Edit", "src/a.py"), {}),
    "32-write-protegido": (F("Write", "CLAUDE.md"), {}),
    "33-write-protegido-override": (F("Edit", "CLAUDE.md"), {"KAIZEN_ALLOW_PROTECTED": " razão boa "}),
    "34-write-protegido-vazio": (F("Edit", "./sub/../CLAUDE.md"), {"KAIZEN_ALLOW_PROTECTED": "  "}),
    "35-notebook": (F("NotebookEdit", "../fora.ipynb", "notebook_path"), {}),
    "36-write-tmp": (F("Write", "/tmp/kf-guard-x.txt"), {}),
    "37-glob-path": ({"tool_name": "Glob", "tool_input": {"path": "/etc"}}, {}),
    "38-sem-alvo": ({"tool_name": "Read", "tool_input": {}}, {}),
    "39-lixo": (None, {}),
    "40-lista": ([1, 2], {}),
    "41-symlink-fora": (F("Write", "link/x.txt"), {}),
    "42-unicode": (B("cat 'ação/.env'"), {}),
}


def _mundo(d, env_extra):
    repo = d / "repo"
    (repo / "src").mkdir(parents=True)
    (repo / "sub").mkdir()
    (repo / "kaizen.config.json").write_text(json.dumps({"protectedFiles": ["CLAUDE.md", "AGENTS.md"]}), encoding="utf-8")
    os.symlink("/etc", repo / "link")
    bin_ = d / "bin"
    bin_.mkdir()
    modo = env_extra.get("GH", "")
    saida = {"verde": '[{"state":"SUCCESS"},{"state":"SKIPPED"}]', "vazio": "[]"}.get(modo, '[{"state":"FAILURE"}]')
    gh = bin_ / "gh"
    gh.write_text(f"#!/bin/sh\necho '{saida}'\n")
    gh.chmod(gh.stat().st_mode | stat.S_IEXEC)
    home = d / "home"
    home.mkdir()
    env = {**os.environ, "PATH": f"{bin_}{os.pathsep}{os.environ['PATH']}", "HOME": str(home), "CLAUDE_PROJECT_DIR": str(repo)}
    env.pop("KAIZEN_ALLOW_PROTECTED", None)
    env.update({k: v for k, v in env_extra.items() if k != "GH"})
    return repo, home, env


def _log(home):
    f = home / ".claude" / "kaizen-guard.log"
    if not f.is_file():
        return ""
    return re.sub(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ ", "", f.read_text(encoding="utf-8"), flags=re.M)


def _correr(cmd, payload, env_extra):
    with tempfile.TemporaryDirectory(prefix="kf-guard-") as tmp:
        d = Path(tmp)
        repo, home, env = _mundo(d, env_extra)
        stdin = b"{nao json" if payload is None else json.dumps(payload).encode("utf-8")
        r = subprocess.run([*cmd], input=stdin, capture_output=True, env=env, cwd=repo)
        norm = lambda b: b.decode("utf-8", "replace").replace(str(d), "<raiz>")  # noqa: E731
        return r.returncode, norm(r.stdout), norm(r.stderr), norm(_log(home).encode())


def test_casos_suficientes():
    assert len(HOOK) >= 15


def test_hook_py_vs_kf_real():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for nome, (payload, env_extra) in HOOK.items():
        assert _correr(PY, payload, env_extra) == _correr([kf, "guard"], payload, env_extra), nome


def _git(d, *a):
    subprocess.run(["git", "-C", str(d), "-c", "user.name=t", "-c", "user.email=t@t", *a], check=True, capture_output=True)


DIFFS = {
    "d1-sem-alteracao": ([], {}, []),
    "d2-protegido": (["CLAUDE.md"], {}, []),
    "d3-protegido-override": (["CLAUDE.md"], {"KAIZEN_ALLOW_PROTECTED": "ok"}, []),
    "d4-nao-protegido": (["a.txt"], {}, []),
    "d5-dois-ordenados": (["b.txt", "AGENTS.md", "CLAUDE.md"], {}, []),
    "d6-base-invalida": (["CLAUDE.md"], {}, ["--base", "nao-existe"]),
}


def test_diff_py_vs_kf_real():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for nome, (ficheiros, env_extra, extra) in DIFFS.items():
        res = []
        for cmd in (PY, [kf, "guard"]):
            with tempfile.TemporaryDirectory(prefix="kf-guard-d-") as tmp:
                d = Path(tmp)
                repo, home, env = _mundo(d, env_extra)
                _git(repo, "init", "-q", "-b", "main")
                (repo / "kaizen.config.json").write_text(json.dumps({"protectedFiles": ["CLAUDE.md", "AGENTS.md"]}), encoding="utf-8")
                _git(repo, "add", "-A")
                _git(repo, "commit", "-qm", "base")
                _git(repo, "checkout", "-qb", "x")
                for f in ficheiros:
                    (repo / f).write_text("x", encoding="utf-8")
                if ficheiros:
                    _git(repo, "add", "-A")
                    _git(repo, "commit", "-qm", "mudar")
                r = subprocess.run([*cmd, "diff", "--repo", str(repo), "--base", "main", *extra], capture_output=True, env=env)
                norm = lambda b, d=d: b.decode("utf-8", "replace").replace(str(d), "<raiz>")  # noqa: E731
                res.append((r.returncode, norm(r.stdout), norm(r.stderr), norm(_log(home).encode())))
        assert res[0] == res[1], nome
