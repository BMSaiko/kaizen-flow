"""Paridade `kf_release.py` vs `kf release` (plan/prepare/publish) com repos git reais em tmp e `gh` falso: mesmo stdout e rc.

Uso: python -m pytest core/scripts/test_orq_release_paridade.py -q
rc: pytest. O lado `kf` salta sem binário (localmente); no CI o binário existe.
"""
import os
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kf_ponte  # noqa: E402

PY = Path(__file__).resolve().parent / "kf_release.py"
KF = kf_ponte.kf_bin()
CL = "# Changelog\n\n## [Unreleased]\n\n## [1.0.0] - 2026-01-01\n\n- velho\n"
CL_ENTRADAS = "# Changelog\n\n## [Unreleased]\n\n### Added\n- coisa\n\n## [1.0.0] - 2026-01-01\n\n- velho\n"


def _env(tmp):
    bin_ = tmp / "bin"
    bin_.mkdir(exist_ok=True)
    gh = bin_ / "gh"
    gh.write_text(f"#!/bin/sh\n[ -f '{tmp}/gh-falha' ] && {{ echo boom >&2; exit 1; }}\necho https://github.com/a/b/pull/9\n", encoding="utf-8")
    gh.chmod(0o755)
    return {
        **os.environ, "PATH": f"{bin_}{os.pathsep}{os.environ['PATH']}",
        "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t",
        "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_SYSTEM": os.devnull,
    }


def _git(repo, env, *a):
    subprocess.run(["git", "-C", str(repo), *a], check=True, capture_output=True, env=env)


def _repo(tmp, nome, commits, changelog=CL, tag="v1.0.0"):
    env = _env(tmp)
    origem, repo = tmp / f"{nome}-o.git", tmp / nome
    subprocess.run(["git", "init", "-q", "--bare", "-b", "main", str(origem)], check=True, env=env)
    subprocess.run(["git", "init", "-q", "-b", "main", str(repo)], check=True, env=env)
    _git(repo, env, "remote", "add", "origin", str(origem))
    (repo / "package.json").write_text('{\n  "name": "x",\n  "version": "1.0.0"\n}\n', encoding="utf-8")
    (repo / "CHANGELOG.md").write_text(changelog, encoding="utf-8")
    _git(repo, env, "add", ".")
    _git(repo, env, "commit", "-q", "-m", "chore: init")
    if tag:
        _git(repo, env, "tag", "-a", tag, "-m", tag)
    for i, (assunto, corpo) in enumerate(commits):
        (repo / f"f{i}.txt").write_text(assunto, encoding="utf-8")
        _git(repo, env, "add", ".")
        _git(repo, env, "commit", "-q", "-m", assunto + (f"\n\n{corpo}" if corpo else ""))
    _git(repo, env, "push", "-q", "-u", "origin", "main")
    return repo, env


def _corre(cmd, env, args):
    r = subprocess.run([*cmd, *args], capture_output=True, text=True, env=env, timeout=60)
    return r.returncode, r.stdout


def _ambos(tmp_path, commits, args, preparar=None, **kw):
    """Corre `.py` e `kf` em repos gémeos (mesmo estado inicial, mesmos nomes relativos)."""
    saidas = []
    for lado, cmd in (("py", [sys.executable, "-I", str(PY)]), ("rs", [KF, "release"])):
        base = tmp_path / lado
        base.mkdir()
        repo, env = _repo(base, "r", commits, **kw)
        if preparar:
            preparar(repo, env, base)
        rc, out = _corre(cmd, env, [args[0], "--repo", str(repo), *args[1:]])
        saidas.append((rc, out.replace(str(base), "<B>")))
    return saidas


needs_kf = pytest.mark.skipif(not KF, reason="binário kf ausente")
FIX, FEAT, BRK = [("fix: a", "")], [("fix: a", ""), ("feat(x): b", "")], [("feat!: c", "")]


@needs_kf
@pytest.mark.parametrize("nome,commits,kw", [
    ("nada", [("docs: x", "")], {}),
    ("fix", FIX, {}),
    ("feat", FEAT, {}),
    ("breaking", BRK, {}),
    ("breaking-corpo", [("docs: x", "BREAKING CHANGE: y")], {}),
    ("entradas", FEAT, {"changelog": CL_ENTRADAS}),
    ("sem-unreleased", FIX, {"changelog": "# C\n\n## [1.0.0] - x\n"}),
    ("sem-tag", FIX, {"tag": ""}),
    ("so-docs-vazio", [("feat: z", "")], {"changelog": "# C\n\n## [Unreleased]\n"}),
])
def test_plan(nome, commits, kw, tmp_path):
    py, rs = _ambos(tmp_path, commits, ["plan", "--data", "2026-02-02"], **kw)
    assert rs == py


@needs_kf
def test_prepare_ok_e_estados(tmp_path):
    py, rs = _ambos(tmp_path, FEAT, ["prepare", "--data", "2026-02-02", "--gate", "true", "--gate", "echo ola"])
    assert rs == py and py[0] == 0


@needs_kf
def test_prepare_gate_vermelho(tmp_path):
    py, rs = _ambos(tmp_path, FIX, ["prepare", "--data", "2026-02-02", "--gate", "true", "--gate", "false"])
    assert rs == py and py[0] == 1


@needs_kf
def test_prepare_gh_falha(tmp_path):
    py, rs = _ambos(tmp_path, FIX, ["prepare", "--data", "2026-02-02", "--gate", "true"], preparar=lambda r, e, b: (b / "gh-falha").write_text(""))
    assert rs == py and py[0] == 5


@needs_kf
def test_prepare_suja_e_nada(tmp_path):
    (tmp_path / "a").mkdir()
    py, rs = _ambos(tmp_path / "a", FIX, ["prepare"], preparar=lambda r, e, b: (r / "sujo.txt").write_text("x"))
    assert rs == py and py[0] == 4
    py, rs = _ambos(tmp_path, [("docs: x", "")], ["prepare"])
    assert rs == py and py[0] == 2


@needs_kf
def test_publish(tmp_path):
    (tmp_path / "1").mkdir()
    py, rs = _ambos(tmp_path / "1", FIX, ["publish"])
    assert rs == py and py[0] == 3

    def pronto(repo, env, base):
        pkg = repo / "package.json"
        pkg.write_text(pkg.read_text().replace("1.0.0", "1.0.1"))
        (repo / "CHANGELOG.md").write_text(CL.replace("## [1.0.0]", "## [1.0.1] - d\n\n- n\n\n## [1.0.0]"))
        _git(repo, env, "add", ".")
        _git(repo, env, "commit", "-q", "-m", "chore: release v1.0.1")
        _git(repo, env, "push", "-q", "origin", "main")

    (tmp_path / "2").mkdir()
    py, rs = _ambos(tmp_path / "2", FIX, ["publish", "--confirmo"], preparar=pronto)
    assert rs == py and py[0] == 0 and "v1.0.1" in py[1]
    (tmp_path / "3").mkdir()
    py, rs = _ambos(tmp_path / "3", FIX, ["publish", "--confirmo"])  # tag v1.0.0 já existe
    assert rs == py and py[0] == 4
    (tmp_path / "4").mkdir()
    py, rs = _ambos(tmp_path / "4", FIX, ["publish", "--confirmo"], preparar=lambda r, e, b: _git(r, e, "switch", "-q", "-c", "outro"))
    assert rs == py and py[0] == 4


@needs_kf
def test_uso_invalido(tmp_path):
    env = _env(tmp_path)
    for args in (["xpto"], [], ["plan", "--nada"]):
        py = subprocess.run([sys.executable, "-I", str(PY), *args], capture_output=True, text=True, env=env).returncode
        rs = subprocess.run([KF, "release", *args], capture_output=True, text=True, env=env).returncode
        assert rs == py == 2, args
