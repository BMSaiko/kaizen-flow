"""Paridade `sp-provas.py` vs `kf sp-provas`: rc, stdout, stderr e ficheiros gerados sobre SPs e repos git em tmp."""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
PY = [sys.executable, "-I", str(HERE / "sp-provas.py")]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")

SLUG = "demo-prova-2026-11-13"

SP = """---
status: Doing
updated: 2026-11-13T00:00:00Z
slug: {slug}
date: 2026-11-13
project: demo
priority: P3
{extra}gates:
  - cmd: python -c "print(1)"
---
# SP

## 3. Objective (single sentence)
Fazer a coisa certa.

## 4. Success criteria (verifiable)
1. [x] primeiro feito
2. segundo por fazer

## Decisões modo auto
- escolhi A em vez de B

## Prova de done
Correu o gate e passou.
Segunda linha de prova.
Docs: skip — fixture
"""

PIX = b"\x89PNG\r\n\x1a\n" + b"0" * 32


def pack(**mud):
    d = {"objetivo": "o", "feito": ["a"], "ficheiros": [], "gates": [], "criterios": {"cumpridos": [], "por_cumprir": []},
         "decisoes_auto": [], "experimentar": ["cmd"], "reverter": ["git revert --no-edit abc"], "pr": "",
         "imagens": [{"ficheiro": "d.svg", "legenda": "l", "tipo": "diagrama"}]}
    d.update(mud)
    return json.dumps(d, ensure_ascii=False)


def sp_text(extra="", body_extra=""):
    return SP.format(slug=SLUG, extra=extra) + body_extra


GEN = [SLUG, "--cwd", "repo"]

CASES = {
    "01-generate": ({}, GEN, {}),
    "02-generate-ui": ({"extra": "ui: sim\n"}, GEN, {}),
    "03-generate-base": ({}, [SLUG, "--cwd", "repo", "--base", "HEAD"], {"commit": True}),
    "04-generate-commit": ({}, GEN, {"commit": True}),
    "05-secret-in-body": ({"body_extra": "\n## Decisões modo auto\n- token = abcdef123456\n"}, GEN, {}),
    "06-unknown-slug": ({}, ["nope", "--cwd", "repo"], {}),
    "07-no-slug": ({}, [], {}),
    "08-bad-option": ({}, ["--zzz"], {}),
    "09-project-filter": ({}, [SLUG, "--project", "demo", "--cwd", "repo"], {}),
    "10-project-mismatch": ({}, [SLUG, "--project", "other", "--cwd", "repo"], {}),
    "11-attach-after": ({}, [SLUG, "--imagem", "shot.png", "--tipo", "depois", "--legenda", "ecra"], {"files": {"shot.png": PIX}}),
    "12-attach-default-type": ({}, [SLUG, "--imagem", "shot.png"], {"files": {"shot.png": PIX}}),
    "13-attach-bad-type": ({}, [SLUG, "--imagem", "shot.png", "--tipo", "x"], {"files": {"shot.png": PIX}}),
    "14-attach-bad-ext": ({}, [SLUG, "--imagem", "shot.gif"], {"files": {"shot.gif": b"x"}}),
    "15-attach-forbidden": ({}, [SLUG, "--imagem", "id_rsa.png"], {"files": {"id_rsa.png": PIX}}),
    "16-attach-missing": ({}, [SLUG, "--imagem", "none.png"], {}),
    "17-regenerate-keeps-manual": ({}, GEN, {"after_attach": True, "files": {"shot.png": PIX}}),
    "18-validate-ok": ({}, ["--validar", "p/provas.json"], {"files": {"p/provas.json": pack().encode()}}),
    "19-validate-missing-field": ({}, ["--validar", "p/provas.json"], {"files": {"p/provas.json": b"{}"}}),
    "20-validate-too-long": ({}, ["--validar", "p/provas.json"], {"files": {"p/provas.json": pack(feito=list("abcdef"), experimentar=list("abcd")).encode()}}),
    "21-validate-danger": ({}, ["--validar", "p/provas.json"], {"files": {"p/provas.json": pack(reverter=["git reset --hard HEAD~1"]).encode()}}),
    "22-validate-ui-needs-after": ({}, ["--validar", "p/provas.json", "--ui"], {"files": {"p/provas.json": pack().encode()}}),
    "23-validate-ui-ok": ({}, ["--validar", "p/provas.json", "--ui"], {"files": {"p/provas.json": pack(imagens=[{"ficheiro": "a.png", "legenda": "l", "tipo": "depois"}]).encode(), "p/a.png": PIX}}),
    "24-validate-secret": ({}, ["--validar", "p/provas.json"], {"files": {"p/provas.json": pack(objetivo="ghp_abcdefghijklmnop").encode()}}),
    "25-validate-bad-criteria": ({}, ["--validar", "p/provas.json"], {"files": {"p/provas.json": pack(criterios={}).encode()}}),
    "26-validate-no-diagram": ({}, ["--validar", "p/provas.json"], {"files": {"p/provas.json": pack(imagens=[]).encode()}}),
    "27-validate-missing-image": ({}, ["--validar", "p/provas.json"], {"files": {"p/provas.json": pack().encode()}}),
}


def git(repo, *args):
    env = {**os.environ, "GIT_AUTHOR_DATE": "2026-01-01T00:00:00Z", "GIT_COMMITTER_DATE": "2026-01-01T00:00:00Z",
           "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t"}
    subprocess.run(["git", *args], cwd=repo, check=True, capture_output=True, env=env)


def run_case(cmd, sp_kw, args, opts):
    with tempfile.TemporaryDirectory(prefix="kf-provas-par-") as tmp:
        d = Path(tmp)
        sp_dir = d / "vault" / "demo" / "sp" / "Doing"
        sp_dir.mkdir(parents=True)
        (sp_dir / f"{SLUG}.md").write_text(sp_text(**sp_kw), encoding="utf-8")
        repo = d / "repo"
        repo.mkdir()
        git(repo, "init", "-q", "-b", "main")
        (repo / "scripts").mkdir()
        (repo / "README.md").write_text("r\n", encoding="utf-8")
        if opts.get("commit"):
            git(repo, "add", "-A")
            git(repo, "commit", "-q", "-m", "init")
        (repo / "scripts" / "novo.py").write_text("x = 1\n", encoding="utf-8")
        (repo / "README.md").write_text("changed\n", encoding="utf-8")
        for rel, data in opts.get("files", {}).items():
            f = d / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(data)
        env = {**os.environ, "KF_RS": "0", "KF_ROOT": str(d / "vault")}
        base = [*cmd, "--root", str(d / "vault")] if args and args[0] != "--validar" and args[0].startswith("--") is False else [*cmd]
        if opts.get("after_attach"):
            subprocess.run([*base, SLUG, "--imagem", "shot.png", "--tipo", "antes"], cwd=d, capture_output=True, env=env, timeout=60)
        r = subprocess.run([*base, *args], cwd=d, capture_output=True, env=env, timeout=60)

        def norm(b):
            return b.decode("utf-8", "replace").replace(str(d), "<root>")

        after = {p.relative_to(d).as_posix(): norm(p.read_bytes()) for p in sorted(d.rglob("*")) if p.is_file() and ".git/" not in p.as_posix()}
        return r.returncode, norm(r.stdout), norm(r.stderr), after


def test_enough_cases():
    assert len(CASES) >= 25


@pytest.mark.parametrize("name", sorted(CASES))
def test_py_vs_kf(name):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    sp_kw, args, opts = CASES[name]
    py = run_case(PY, sp_kw, args, opts)
    rs = run_case([kf, "sp-provas"], sp_kw, args, opts)
    assert py == rs, name
