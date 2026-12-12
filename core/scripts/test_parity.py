import json
import os
import shutil
import subprocess
import sys
from pathlib import Path

import pytest

import parity

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]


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


def test_newline_final_divergente_apanhado_pelo_fallback():
    a = _py("import sys; sys.stdout.write('x')")
    b = _py("print('x')")
    d = parity.run_parity({"name": "newline", "args": []}, a, b)
    assert d.startswith("py != rs mas _lines coincide")
    assert "'x'" in d and "'x\\n'" in d


def test_ficheiros_do_caso_e_args_chegam_aos_dois_lados():
    code = "import sys; print(open('in.txt').read(), sys.argv[1:])"
    case = {"name": "in", "args": ["x"], "files": {"in.txt": "dados"}}
    assert parity.run_parity(case, _py(code), _py(code)) == ""


def test_env_do_caso_chega_aos_dois_lados_e_resolve_o_diretorio_do_caso():
    code = "import os; print(os.environ['KF_X'].endswith('/a'), os.path.samefile(os.environ['KF_X'][:-2], os.getcwd()), os.environ.get('PATH') is not None)"
    case = {"name": "env", "args": [], "env": {"KF_X": "{root}/a"}}
    assert parity._run(_py(code), case)["stdout"].split() == ["True", "True", "True"]
    assert parity.run_parity(case, _py(code), _py(code)) == ""


def test_lado_python_forca_kf_rs_0_para_nao_delegar_no_kf():
    code = "import os; print(os.environ.get('KF_RS'))"
    case = {"name": "kf_rs", "args": [], "env": {"KF_RS": "da-stop"}}
    assert parity._run(_py(code), case, forca_python=True)["stdout"] == "da-stop\n"
    assert parity._run(_py(code), {"name": "kf_rs", "args": []}, forca_python=True)["stdout"] == "0\n"
    assert parity._run(_py(code), {"name": "kf_rs", "args": []})["stdout"] == "None\n"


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


_COMPILADO: set[tuple[str, str]] = set()


def _kf_bin():
    """`kf` fresco: `KF_BIN` tal e qual; se já há binário (release, senão debug), `cargo build` do mesmo perfil
    (incremental, no-op se fresco) uma vez por sessão. Sem binário: None (skip). Sem `cargo`: falha com a instrução."""
    explicito = os.environ.get("KF_BIN", "")
    if explicito and Path(explicito).is_file():
        return explicito
    exe = "kf.exe" if os.name == "nt" else "kf"
    rust = ROOT / "rust"
    for perfil in ("release", "debug"):
        bin_ = rust / "target" / perfil / exe
        if bin_.is_file():
            break
    else:
        return None
    if (rust / "Cargo.toml").is_file() and (str(rust), perfil) not in _COMPILADO:
        instrucao = f"cargo build {'--release ' if perfil == 'release' else ''}--manifest-path rust/Cargo.toml"
        cargo = shutil.which("cargo")
        if not cargo:
            pytest.fail(f"binário kf pode estar velho e `cargo` não está no PATH: corre `{instrucao}` ou define KF_BIN", pytrace=False)
        cmd = [cargo, "build", *(["--release"] if perfil == "release" else []), "--manifest-path", str(rust / "Cargo.toml")]
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode:
            pytest.fail(f"cargo build falhou (rc {r.returncode}): {(r.stderr or r.stdout).strip()[-500:]}", pytrace=False)
        _COMPILADO.add((str(rust), perfil))
    return str(bin_)


def test_caso_version_golden_real():
    """Caso de exemplo: `kf version` reproduz o golden congelado; salta se o binário não foi compilado."""
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    cases = parity.load_cases([HERE / "fixtures" / "parity-version"])
    assert [c["name"] for c in cases] == ["01-normal", "02-args-ignorados"]
    for c in cases:
        assert parity.run_golden_conteudo(c, [kf, "version"]) == ""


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


def test_args_substituem_o_diretorio_do_caso_em_ambos_os_lados():
    cmd = [sys.executable, "-c", "import sys;print(open(sys.argv[1]).read(), end='')"]
    caso = {"args": ["{root}/in.txt"], "files": {"in.txt": "dados"}}
    assert parity._run(cmd, caso)["stdout"] == "dados"
    assert parity.correr_conteudo(cmd, caso)[1] == "dados"


def test_run_golden_escolhe_o_formato_pela_chave_do_golden():
    cmd = [sys.executable, "-c", "print('a')"]
    caso = {"name": "c", "args": [], "golden": parity.conteudo_golden(cmd, {"args": []})}
    assert parity.run_golden(caso, cmd) == ""
    assert parity.run_golden(caso, [sys.executable, "-c", "print('b')"]) == "diverge do golden: c"


def test_run_golden_diverge_devolve_diff(monkeypatch):
    import parity

    monkeypatch.setattr(parity, "_run", lambda cmd, case: {"rc": 0, "touched": [], "stdout": "b\n"})
    out = parity.run_golden({"name": "c", "golden": {"rc": 0, "touched": [], "stdout": "a\n"}}, ["x"])
    assert "golden (c)" in out and "-a" in out and "+b" in out


class _FakeChild:
    def __init__(self, is_file, is_dir):
        self._is_file = is_file
        self._is_dir = is_dir

    def is_file(self):
        return self._is_file

    def is_dir(self):
        return self._is_dir


class _FakePath:
    def __init__(self, spec):
        self._spec = spec
        self._s = spec.get("name", "")

    def is_dir(self):
        return self._spec.get("is_dir", True)

    @property
    def parents(self):
        return []

    def __truediv__(self, other):
        marker = self._spec.get("marker", False)
        if other == "AGENTS.md":
            return _FakeChild(is_file=marker, is_dir=False)
        if other == ".claude":
            return _FakeChild(is_file=False, is_dir=marker)
        return _FakeChild(False, False)

    def __str__(self):
        return self._s


class _FakeResult:
    def __init__(self, rc):
        self.returncode = rc


class _FakeSubprocess:
    def __init__(self, run_fn):
        self.run = run_fn


class _FakeTempfile:
    def __init__(self, tmp):
        self._tmp = tmp

    def gettempdir(self):
        return self._tmp


def _fake_base_isolada(monkeypatch, specs, tmp="/var/tmp"):
    def factory(cand):
        return _FakePath(specs.get(cand, {"is_dir": False, "name": cand}))

    def run_fn(cmd, cwd=None, capture_output=True):
        rc = specs.get(str(cwd), {}).get("git_rc", 1)
        return _FakeResult(rc)

    monkeypatch.setattr(parity, "Path", factory)
    monkeypatch.setattr(parity, "subprocess", _FakeSubprocess(run_fn))
    monkeypatch.setattr(parity, "tempfile", _FakeTempfile(tmp))


def test_base_isolada_salta_candidato_nao_diretorio(monkeypatch):
    _fake_base_isolada(monkeypatch, {
        "/tmp": {"is_dir": False, "name": "/tmp"},
        "/var/tmp": {"is_dir": True, "git_rc": 1, "marker": False, "name": "/var/tmp"},
    })
    assert parity._base_isolada() == "/var/tmp"


def test_base_isolada_salta_candidato_em_repo_git(monkeypatch):
    _fake_base_isolada(monkeypatch, {
        "/tmp": {"is_dir": True, "git_rc": 0, "name": "/tmp"},
        "/var/tmp": {"is_dir": True, "git_rc": 1, "marker": False, "name": "/var/tmp"},
    })
    assert parity._base_isolada() == "/var/tmp"


def test_base_isolada_salta_candidato_com_marcador(monkeypatch):
    _fake_base_isolada(monkeypatch, {
        "/tmp": {"is_dir": True, "git_rc": 1, "marker": True, "name": "/tmp"},
        "/var/tmp": {"is_dir": True, "git_rc": 1, "marker": False, "name": "/var/tmp"},
    })
    assert parity._base_isolada() == "/var/tmp"


def test_base_isolada_devolve_none_sem_candidata_valida(monkeypatch):
    _fake_base_isolada(monkeypatch, {
        "/tmp": {"is_dir": True, "git_rc": 0, "name": "/tmp"},
        "/var/tmp": {"is_dir": True, "git_rc": 0, "name": "/var/tmp"},
    })
    assert parity._base_isolada() is None


def test_tmp_dir_isolar_sem_base_levanta_runtime_error(monkeypatch):
    monkeypatch.setattr(parity, "_base_isolada", lambda: None)
    with pytest.raises(RuntimeError) as exc:
        parity._tmp_dir({"isolar": True, "name": "caso-x"}, "kf-parity-")
    assert "caso-x" in str(exc.value)


def test_cwd_do_caso_invalido_levanta_value_error(tmp_path):
    with pytest.raises(ValueError):
        parity._cwd_do_caso(tmp_path, {"name": "c", "cwd": "../fora"})
    with pytest.raises(ValueError):
        parity._cwd_do_caso(tmp_path, {"name": "c", "cwd": "/absoluto"})


def _caso_golden(tmp_path, stdout):
    f = tmp_path / "c.json"
    f.write_text(json.dumps({"name": "g", "args": [], "golden": {"rc": 0, "stdout": stdout, "ficheiros": {}}}), encoding="utf-8")
    return f


def test_main_golden_ok_devolve_0(tmp_path, capsys):
    f = _caso_golden(tmp_path, "42\n")
    rc = parity.main(["--golden", "--rs", f"{sys.executable} -c print(42)", str(f)])
    out = capsys.readouterr().out
    assert rc == 0 and "OK" in out and "g" in out


def test_main_golden_diverge_devolve_1(tmp_path, capsys):
    f = _caso_golden(tmp_path, "outro\n")
    rc = parity.main(["--golden", "--rs", f"{sys.executable} -c print(42)", str(f)])
    out = capsys.readouterr().out
    assert rc == 1 and "DIFF" in out
