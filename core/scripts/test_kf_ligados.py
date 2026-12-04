"""Fecho vs kaizen-flow: um SP que altera ficheiros ligados ao pacote só fecha com o link feito e o clone limpo."""
import os
import re
import subprocess
import sys
from pathlib import Path

import pytest

SCRIPTS = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS))
import kf_ligados  # noqa: E402

PROJECT = "demo"
FILL = "conteúdo de teste"


from conftest import executar_cli as run, kf_sp_move, kf_sp_new  # noqa: E402
from test_parity import _kf_bin  # noqa: E402


@pytest.fixture
def cenario(tmp_path):
    """Vault com um SP em Doing, repo com scripts/wt_redirect.py novo e pacote kf falso em core/scripts."""
    vault = tmp_path / "vault"
    (vault / PROJECT).mkdir(parents=True)
    repo = tmp_path / "repo"
    subprocess.run(["git", "init", "-q", str(repo)], check=True)
    (repo / "scripts").mkdir()
    (repo / "scripts" / "wt_redirect.py").write_text("# versão nova\n", encoding="utf-8")
    (repo / "outro.txt").write_text("x", encoding="utf-8")
    core = tmp_path / "pkg" / "core" / "scripts"
    core.mkdir(parents=True)
    (core / "wt_redirect.py").write_text("# versão nova\n", encoding="utf-8")
    gate = f'"{sys.executable}" -c "import sys; sys.exit(0)"'
    assert kf_sp_new("--root", str(vault), "--project", PROJECT, "--slug", "s1",
               "--priority", "P3", "--gate", gate)[0] == 0
    f = next((vault / PROJECT / "sp" / "TODO").glob("*s1-*.md"))
    f.write_text(re.sub(r"(## \d\. [^\n]*\n)\n+", rf"\1\n{FILL}\n\n", f.read_text(encoding="utf-8")), encoding="utf-8")
    f.write_text(f.read_text(encoding="utf-8") + "\n## Docs\nDocs: skip — fixture\n", encoding="utf-8")
    assert kf_sp_move("--root", str(vault), "--project", PROJECT, f.stem, "doing")[0] == 0
    return tmp_path


FAKE_KF = """#!{py}
import os, sys
a = sys.argv
if a[1] != "link":
    os.execv(os.environ["REAL_KF"], [os.environ["REAL_KF"], *a[1:]])
core = a[a.index("--core") + 1]
vault = a[a.index("--vault") + 1]
for nome in sorted(os.listdir(os.path.join(core, "scripts"))):
    alvo = os.path.join(vault, "scripts", nome)
    if os.path.isfile(alvo) and not os.path.islink(alvo):
        print("copia: scripts/" + nome)
"""


def fechar(base, env=None):
    fake = base / ("fake-kf.bat" if os.name == "nt" else "fake-kf")
    if not fake.exists():
        if os.name == "nt":
            (base / "fake_kf.py").write_text(FAKE_KF.split("\n", 1)[1], encoding="utf-8")
            fake.write_text(f'@"{sys.executable}" "{base / "fake_kf.py"}" %*\r\n', encoding="utf-8")
        else:
            fake.write_text(FAKE_KF.format(py=sys.executable), encoding="utf-8")
            fake.chmod(0o755)
    return run("sp-fechar.py", "--root", str(base / "vault"), "--project", PROJECT, next((base / "vault" / PROJECT / "sp" / "Doing").glob("*s1-*.md")).stem,
               "--sem-budget", "--sem-prova", "teste", "--commit-dir", str(base / "repo"),
               env={"KAIZEN_FLOW_HOME": str(base / "pkg"), "KF_BIN": str(fake), "REAL_KF": _kf_bin() or "", **(env or {})})


def done(base):
    return list((base / "vault" / PROJECT / "sp" / "Done").glob("*s1-*.md"))


def test_sem_ficheiros_kf_fecha(cenario):
    (cenario / "repo" / "scripts" / "wt_redirect.py").unlink()  # só sobra outro.txt
    (cenario / "pkg" / "core" / "scripts" / "wt_redirect.py").write_text("# diferente\n", encoding="utf-8")
    rc, out, err = fechar(cenario)
    assert rc == 0, out + err
    assert done(cenario)


def _ligar(base):
    """Substitui a cópia do repo por um symlink para o pacote (estado final do `kf link --apply`)."""
    alvo = base / "repo" / "scripts" / "wt_redirect.py"
    alvo.unlink()
    alvo.symlink_to(base / "pkg" / "core" / "scripts" / "wt_redirect.py")


def test_ficheiro_kf_ligado_fecha(cenario):
    _ligar(cenario)
    assert (cenario / "repo" / "scripts" / "wt_redirect.py").is_symlink()
    rc, out, err = fechar(cenario)
    assert rc == 0, out + err
    assert done(cenario)


def test_link_pendente_bloqueia(cenario):
    """Cópia regular idêntica (ainda não ligada) ou divergente: bloqueia e aponta o pull + --apply."""
    rc, out, _err = fechar(cenario)
    assert rc == 1
    assert "kf link --apply" in out and "wt_redirect.py" in out and "/kaizen-sync" not in out
    assert not done(cenario)
    assert not list((cenario / "repo").glob("COMMIT_*.md"))
    (cenario / "pkg" / "core" / "scripts" / "wt_redirect.py").write_text("# outra\n", encoding="utf-8")
    assert fechar(cenario)[0] == 1


def test_clone_sujo_bloqueia(cenario):
    _ligar(cenario)
    pkg = cenario / "pkg"
    subprocess.run(["git", "init", "-q", str(pkg)], check=True)
    (pkg / "novo.txt").write_text("x", encoding="utf-8")
    rc, out, _err = fechar(cenario)
    assert rc == 1
    assert "sujo" in out and "git pull --ff-only" in out
    assert not done(cenario)


def test_clone_limpo_fecha(cenario):
    _ligar(cenario)
    pkg = cenario / "pkg"
    subprocess.run(["git", "init", "-q", str(pkg)], check=True)
    subprocess.run(["git", "-C", str(pkg), "add", "-A"], check=True)
    subprocess.run(["git", "-C", str(pkg), "-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "x"], check=True)
    rc, out, err = fechar(cenario)
    assert rc == 0, out + err
    assert done(cenario)


def test_sem_pacote_no_disco_nao_bloqueia(cenario):
    rc, out, err = fechar(cenario, env={"KAIZEN_FLOW_HOME": str(cenario / "nao-existe")})
    assert rc == 0, out + err


def test_ligados_e_core_dir(cenario):
    core = cenario / "pkg" / "core" / "scripts"
    assert kf_ligados.core_dir(cenario / "pkg") == core
    assert kf_ligados.ligados(core) == ["wt_redirect.py"]
    assert kf_ligados.core_dir(cenario / "nada") is None
