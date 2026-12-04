"""Parity of `sp-new.py` vs `kf sp-new`: stdout, stderr, rc and generated files on a temporary root."""
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
PY = [sys.executable, "-I", str(HERE / "sp-new.py")]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="kaizen-flow layout missing")

EXISTING = (
    "---\nstatus: TODO\ncreated: 2026-11-13T00:00:00Z\nupdated: 2026-11-13T00:00:00Z\nphase: SP\n"
    "slug: proj-base-2026-11-13\ndate: 2026-11-13\nproject: proj\npriority: P1\nmodo: manual\n---\n# base\n"
)

CASES = {
    "01-simple": ["--slug", "alpha", "--priority", "P2"],
    "02-priority-p1": ["--slug", "alpha", "--priority", "P1"],
    "03-auto": ["--slug", "alpha", "--priority", "P2", "--modo", "auto", "--commit", "auto", "--push", "auto", "--pr", "auto", "--merge", "auto"],
    "04-permissoes-all": ["--slug", "alpha", "--priority", "P2", "--permissoes", "all"],
    "05-permissoes-some": ["--slug", "alpha", "--priority", "P2", "--permissoes", "commit,push"],
    "06-gate-prova": ["--slug", "alpha", "--priority", "P2", "--gate", "cargo test -p kf-sp", "--prova", "cargo test"],
    "07-two-gates": ["--slug", "alpha", "--priority", "P2", "--gate", "cargo test", "--gate", "cargo clippy"],
    "08-profile": ["--slug", "alpha", "--priority", "P2", "--perfil", "autonomo", "--max-tentativas", "3", "--parar-se", "gate-falha,custo"],
    "09-escopo": ["--slug", "alpha", "--priority", "P2", "--escopo", "a;b", "--fora-de-escopo", "c"],
    "10-decisao": ["--slug", "alpha", "--priority", "P2", "--decisao", "use rust", "--decisao", "no python"],
    "11-ui": ["--slug", "alpha", "--priority", "P2", "--ui"],
    "12-michi": ["--slug", "alpha", "--priority", "P2", "--michi", "complexo"],
    "13-origem": ["--slug", "alpha", "--priority", "P2", "--origem", "proj-base-2026-11-13"],
    "14-parent": ["--slug", "alpha", "--priority", "P2", "--parent", "base"],
    "15-depends": ["--slug", "alpha", "--priority", "P2", "--depends-on", "base"],
    "16-parent-missing": ["--slug", "alpha", "--priority", "P2", "--parent", "nothing"],
    "17-duplicate": ["--slug", "base", "--priority", "P2"],
    "18-sizing": ["--slug", "alpha", "--ficheiros", "3", "--horas", "2"],
    "19-sizing-large": ["--slug", "alpha", "--ficheiros", "40", "--horas", "30", "--risco", "alto"],
    "20-no-priority": ["--slug", "alpha"],
    "21-no-slug": ["--priority", "P2"],
    "22-bad-project": ["--project", "ghost", "--slug", "alpha", "--priority", "P2"],
    "23-bad-priority": ["--slug", "alpha", "--priority", "P9"],
    "24-bad-permissoes": ["--slug", "alpha", "--priority", "P2", "--permissoes", "zzz"],
    "25-program": ["--program", "prog", "--children", "a,b:a,c:a+b", "--priority", "P2"],
    "26-program-cycle": ["--program", "prog", "--children", "a:b,b:a", "--priority", "P2"],
    "27-program-no-children": ["--program", "prog", "--priority", "P2"],
    "28-unknown-option": ["--slug", "alpha", "--priority", "P2", "--zzz"],
}


def _run(cmd, args):
    with tempfile.TemporaryDirectory(prefix="kf-new-") as tmp:
        d = Path(tmp)
        todo = d / "proj" / "sp" / "TODO"
        todo.mkdir(parents=True)
        (todo / "proj-base-2026-11-13.md").write_text(EXISTING, encoding="utf-8")
        full = list(args)
        if "--project" not in full:
            full = ["--project", "proj", *full]
        repo = d / "repo"
        (repo / ".claude").mkdir(parents=True)
        shutil.copy(HERE.parent / ".claude" / "modelos.json", repo / ".claude" / "modelos.json")
        subprocess.run(["git", "init", "-q", str(repo)], check=True)
        r = subprocess.run([*cmd, *full, "--root", str(d)], capture_output=True, cwd=repo)
        norm = lambda b: b.decode("utf-8", "replace").replace(str(d), "<root>")  # noqa: E731
        files = {str(p.relative_to(d)): p.read_bytes() for p in sorted(d.rglob("*.md")) if "repo" not in p.relative_to(d).parts}
        return r.returncode, norm(r.stdout), norm(r.stderr), files


def test_enough_cases():
    assert len(CASES) >= 25


@pytest.mark.parametrize("name", sorted(CASES))
def test_py_vs_kf(name):
    kf = _kf_bin()
    if not kf:
        pytest.skip("kf binary not built")
    py, rs = _run(PY, CASES[name]), _run([kf, "sp-new"], CASES[name])
    if name == "28-unknown-option":
        assert py[0] == rs[0] != 0
    else:
        assert py == rs
