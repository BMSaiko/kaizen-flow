"""Paridade `michi-checkpoint.py` vs `kf michi-checkpoint` em repos git reais (rc, stdout, store e árvore de trabalho)."""
import os
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
PY = [sys.executable, "-I", str(HERE / "michi-checkpoint.py")]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")

ENV = {
    **os.environ,
    "GIT_AUTHOR_NAME": "t", "GIT_AUTHOR_EMAIL": "t@t", "GIT_COMMITTER_NAME": "t", "GIT_COMMITTER_EMAIL": "t@t",
    "GIT_AUTHOR_DATE": "2026-01-01T00:00:00Z", "GIT_COMMITTER_DATE": "2026-01-01T00:00:00Z",
    "GIT_CONFIG_GLOBAL": os.devnull, "GIT_CONFIG_SYSTEM": os.devnull,
}


def _git(repo, *a):
    subprocess.run(["git", "-C", str(repo), *a], check=True, capture_output=True, env=ENV)


def _escrever(repo, ficheiros):
    for rel, txt in ficheiros.items():
        f = repo / rel
        if txt is None:
            f.unlink(missing_ok=True)
        else:
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(txt.encode("utf-8"))


def _mundo(base):
    repo, store = base / "repo", base / "store"
    repo.mkdir()
    store.mkdir()
    _git(repo, "init", "-q", "-b", "main")
    _escrever(repo, {"a.txt": "a\n", "b.txt": "b\n", "d/c.txt": "c\n", "ç.txt": "cedilha\n"})
    _git(repo, "add", "-A")
    _git(repo, "commit", "-q", "-m", "init")
    return repo, store


def _arvore(raiz):
    return {p.relative_to(raiz).as_posix(): p.read_bytes() for p in sorted(raiz.rglob("*")) if p.is_file() and ".git" not in p.relative_to(raiz).parts}


def _passo(cmd, base, repo, store, args):
    args = [a.replace("{repo}", str(repo)).replace("{store}", str(store)) for a in args]
    r = subprocess.run([*cmd, *args], cwd=repo, capture_output=True, env=ENV)
    return r.returncode, r.stdout.decode("utf-8", "replace").replace(str(base), "<raiz>")


S = ["--slug", "s", "--repo", "{repo}", "--dir", "{store}"]
SAVE, RESTORE, APPLY = ["save", *S], ["restore", *S], ["restore", *S, "--apply"]

CENARIOS = {
    "01-save-limpo": [(None, SAVE)],
    "02-save-sujo": [({"a.txt": "mudado\n"}, SAVE)],
    "03-save-novo-ficheiro": [({"novo.txt": "n\n"}, SAVE)],
    "04-save-apagado": [({"b.txt": None}, SAVE)],
    "05-save-unicode": [({"ç.txt": "outro\n", "é/ü.txt": "u\n"}, SAVE)],
    "06-list-vazio": [(None, ["list", *S])],
    "07-list-dois": [(None, SAVE), ({"a.txt": "x\n"}, SAVE), (None, ["list", *S])],
    "08-restore-sem-checkpoint": [(None, RESTORE)],
    "09-restore-plano": [(None, SAVE), ({"a.txt": "depois\n"}, RESTORE)],
    "10-restore-apply-tracked": [(None, SAVE), ({"a.txt": "depois\n"}, APPLY)],
    "11-restore-apply-novo-apagado": [(None, SAVE), ({"novo.txt": "n\n"}, APPLY)],
    "12-restore-sujo-antes-volta-ao-sujo": [({"a.txt": "meu\n"}, SAVE), ({"a.txt": "michi\n"}, APPLY)],
    "13-restore-apagado-recria": [(None, SAVE), ({"b.txt": None}, APPLY)],
    "14-restore-apagado-antes-mantem": [({"b.txt": None}, SAVE), ({"b.txt": None}, APPLY)],
    "15-restore-n-explicito": [(None, SAVE), ({"a.txt": "1\n"}, SAVE), ({"a.txt": "2\n"}, ["restore", *S, "--n", "1", "--apply"])],
    "16-restore-n-inexistente": [(None, SAVE), (None, ["restore", *S, "--n", "9"])],
    "17-restore-only": [(None, SAVE), ({"a.txt": "1\n", "b.txt": "2\n"}, ["restore", *S, "--only", "a.txt", "--apply"])],
    "18-restore-only-fora-do-repo": [(None, SAVE), (None, ["restore", *S, "--only", "../x"])],
    "19-slug-invalido": [(None, ["save", "--slug", "-x", "--repo", "{repo}", "--dir", "{store}"])],
    "20-sem-slug": [(None, ["save", "--repo", "{repo}", "--dir", "{store}"])],
    "21-cmd-invalido": [(None, ["apagar", *S])],
    "22-n-nao-inteiro": [(None, ["restore", *S, "--n", "x"])],
    "23-repo-nao-git": [(None, ["save", "--slug", "s", "--repo", "{store}", "--dir", "{store}"])],
    "24-subpasta": [({"d/c.txt": "novo\n", "d/e/f.txt": "f\n"}, SAVE), ({"d/c.txt": "outro\n"}, APPLY)],
}


def test_casos_suficientes():
    assert len(CENARIOS) >= 15


def test_py_vs_kf_real():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for nome, passos in CENARIOS.items():
        res = {}
        for lado, cmd in (("py", PY), ("rs", [kf, "michi-checkpoint"])):
            with tempfile.TemporaryDirectory(prefix="kf-mc-") as tmp:
                base = Path(tmp)
                repo, store = _mundo(base)
                saidas = []
                for mutar, args in passos:
                    if mutar:
                        _escrever(repo, mutar)
                    saidas.append((_passo(cmd, base, repo, store, args), _arvore(repo), _arvore(store)))
                res[lado] = saidas
        assert res["py"] == res["rs"], nome
