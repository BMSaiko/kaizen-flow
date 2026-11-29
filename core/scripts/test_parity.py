import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

import parity

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
FIXTURES = HERE / "fixtures" / "parity"


def _py(code):
    return [sys.executable, "-c", code]


def test_caso_igual_passa():
    code = "import sys; print('olá'); open('out.txt','w').write('x'); sys.exit(3)"
    assert parity.run_parity({"name": "igual", "args": []}, _py(code), _py(code)) == ""


def test_rc_stdout_e_ficheiros_divergentes_falham_com_diff():
    a = _py("print('a'); open('f.txt','w').write('1')")
    b = _py("import sys; print('b'); open('g.txt','w').write('1'); sys.exit(1)")
    d = parity.run_parity({"name": "diverge", "args": []}, a, b)
    assert d.startswith("--- py (diverge)")
    for esperado in ("-rc: 0", "+rc: 1", "-a", "+b", "-touched: f.txt", "+touched: g.txt"):
        assert esperado in d


def test_ficheiros_do_caso_e_args_chegam_aos_dois_lados():
    code = "import sys; print(open('in.txt').read(), sys.argv[1:])"
    case = {"name": "in", "args": ["x"], "files": {"in.txt": "dados"}}
    assert parity.run_parity(case, _py(code), _py(code)) == ""


def test_env_do_caso_chega_aos_dois_lados_e_resolve_o_diretorio_do_caso():
    code = "import os; print(os.environ['KF_X'].endswith('/a'), os.path.samefile(os.environ['KF_X'][:-2], os.getcwd()), os.environ.get('PATH') is not None)"
    case = {"name": "env", "args": [], "env": {"KF_X": "{root}/a"}}
    assert parity._run(_py(code), case)["stdout"].split() == ["True", "True", "True"]
    assert parity.run_parity(case, _py(code), _py(code)) == ""


def test_main_devolve_1_e_imprime_o_diff(tmp_path, capsys):
    f = tmp_path / "c.json"
    f.write_text('{"name": "m", "args": []}')
    um, dois = tmp_path / "um.py", tmp_path / "dois.py"
    um.write_text("print(1)")
    dois.write_text("print(2)")
    py = f'"{sys.executable}" "{um}"'
    assert parity.main(["--py", py, "--rs", py, str(f)]) == 0
    assert parity.main(["--py", py, "--rs", f'"{sys.executable}" "{dois}"', str(f)]) == 1
    assert "DIFF m" in capsys.readouterr().out


_COMPILADO = set()


def _kf_bin():
    """`kf` fresco: `KF_BIN` tal e qual; senão `cargo build --release` (incremental, no-op se fresco) uma vez por sessão.

    Sem `cargo`: falha com a instrução (não salta); None só sem fontes Rust nem binário.
    """
    explicito = os.environ.get("KF_BIN", "")
    if explicito and Path(explicito).is_file():
        return explicito
    exe = "kf.exe" if os.name == "nt" else "kf"
    rust = ROOT / "rust"
    release = rust / "target" / "release" / exe
    if not (rust / "Cargo.toml").is_file():
        return str(release) if release.is_file() else None
    if str(rust) not in _COMPILADO:
        cargo = shutil.which("cargo")
        if not cargo:
            pytest.fail("binário kf não verificável sem `cargo`: corre `cargo build --release --manifest-path rust/Cargo.toml` ou define KF_BIN", pytrace=False)
        r = subprocess.run([cargo, "build", "--release", "--manifest-path", str(rust / "Cargo.toml")], capture_output=True, text=True)
        if r.returncode:
            pytest.fail(f"cargo build falhou (rc {r.returncode}): {(r.stderr or r.stdout).strip()[-500:]}", pytrace=False)
        _COMPILADO.add(str(rust))
    return str(release)


def test_caso_version_py_vs_kf_real():
    """Caso de exemplo: kaizen version (.py) igual ao `kf version`; salta se o binário não foi compilado."""
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    cases = parity.load_cases([FIXTURES])
    assert [c["name"] for c in cases] == ["version"]
    for c in cases:
        assert parity.run_parity(c, [sys.executable, str(HERE / "kf_version.py")], [kf]) == ""


def test_entrypoint_script(monkeypatch, tmp_path):
    import runpy
    f = tmp_path / "c.json"
    f.write_text('{"name": "m", "args": []}')
    py = f'"{sys.executable}" "{tmp_path / "x.py"}"'
    (tmp_path / "x.py").write_text("print(1)")
    monkeypatch.setattr(sys, "argv", ["parity.py", "--py", py, "--rs", py, str(f)])
    with pytest.raises(SystemExit) as e:
        runpy.run_path(str(Path(parity.__file__)), run_name="__main__")
    assert e.value.code == 0


def test_correr_conteudo_devolve_rc_stdout_normalizado_e_ficheiros():
    cmd = [sys.executable, "-c", "import sys;open('o.txt','w').write('x');print('feito');sys.exit(3)"]
    rc, out, ficheiros = parity.correr_conteudo(cmd, {"args": [], "files": {"d/a.txt": "ola"}})
    assert rc == 3
    assert out.strip() == "feito"
    assert ficheiros == {"d/a.txt": b"ola", "o.txt": b"x"}


def test_correr_conteudo_env_e_args():
    cmd = [sys.executable, "-c", "import os,sys;print(os.environ['KF_T'],sys.argv[1])"]
    rc, out, _ = parity.correr_conteudo(cmd, {"args": ["z"], "env": {"KF_T": "v"}})
    assert (rc, out.strip()) == (0, "v z")
