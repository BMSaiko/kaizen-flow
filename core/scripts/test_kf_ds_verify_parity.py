"""Paridade `ds-verify.py` vs `kf ds-verify`: driver Node falso, mesmo rc/stdout/stderr/relatorio.json."""

import json
import os
from dataclasses import dataclass
import re
import shutil
import struct
import subprocess
import sys
import zlib
from pathlib import Path

import pytest

from test_parity import _kf_bin

AQUI = Path(__file__).resolve().parent
URL_MORTA = "http://127.0.0.1:9"
BPS = ["sm", "md", "xl"]

DRIVER_FALSO = """
const fs = require('fs');
let data = '';
process.stdin.on('data', (d) => { data += d; });
process.stdin.on('end', () => {
  const inp = JSON.parse(data);
  if (process.env.KF_FAKE_SEMBROWSER) {
    process.stdout.write(JSON.stringify({ semBrowser: true, motivo: 'sem browser (falso)' }) + '\\n');
    return;
  }
  const viol = process.env.KF_FAKE_VIOL ? JSON.parse(process.env.KF_FAKE_VIOL) : [];
  const shots = [];
  for (const rota of inp.rotas) {
    for (const bp of Object.keys(inp.breakpoints)) {
      const ficheiro = inp.destino + '/' + inp.slugs[rota] + '-' + bp + '.png';
      fs.copyFileSync(process.env.KF_FAKE_PNG, ficheiro);
      shots.push({ rota: rota, bp: bp, ficheiro: ficheiro });
    }
  }
  process.stdout.write(JSON.stringify({ violacoes: viol, screenshots: shots }) + '\\n');
});
"""


def _png(cor):
    def chunk(tipo, corpo):
        return (struct.pack(">I", len(corpo)) + tipo + corpo
                + struct.pack(">I", zlib.crc32(tipo + corpo) & 0xFFFFFFFF))

    largura = altura = 2
    cru = b"".join(b"\x00" + bytes(cor) * largura for _ in range(altura))
    ihdr = struct.pack(">IIBBBBB", largura, altura, 8, 2, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr)
            + chunk(b"IDAT", zlib.compress(cru)) + chunk(b"IEND", b""))


VERMELHO = _png((255, 0, 0))
VERDE = _png((0, 255, 0))


@pytest.fixture
def kf():
    bin_ = _kf_bin()
    if bin_ is None:
        pytest.skip("sem binário kf")
    return bin_


@pytest.fixture(scope="module")
def scripts(tmp_path_factory):
    d = tmp_path_factory.mktemp("ds_scripts")
    for nome in ("ds-verify.py", "ds_core.py", "painel_backend.py"):
        shutil.copy(AQUI / nome, d / nome)
    (d / "ds_verify_driver.js").write_text(DRIVER_FALSO)
    (d / "vermelho.png").write_bytes(VERMELHO)
    (d / "verde.png").write_bytes(VERDE)
    return d


def _config(repo, design_extra=None):
    design = {"url": URL_MORTA, "rotas": ["/"]}
    if design_extra:
        design.update(design_extra)
    repo.mkdir(parents=True, exist_ok=True)
    (repo / "kaizen.config.json").write_text(json.dumps({"design": design}))


def _baselines(repo, png):
    base = repo / "design" / "baselines"
    base.mkdir(parents=True, exist_ok=True)
    for bp in BPS:
        (base / f"home-{bp}.png").write_bytes(png)


def _pares(tmp_path):
    py, rs = tmp_path / "py", tmp_path / "rs"
    py.mkdir(exist_ok=True)
    rs.mkdir(exist_ok=True)
    return py, rs


@dataclass
class _Ctx:
    scripts: Path
    kf: str
    tmp_path: Path
    env_extra: dict | None = None
    args_rs: list | None = None


def _correr(ctx, args):
    repo_py, repo_rs = _pares(ctx.tmp_path)
    env = dict(os.environ)
    env.pop("KF_DS_DRIVER", None)
    if ctx.env_extra:
        env.update(ctx.env_extra)
    py = subprocess.run([sys.executable, "-I", str(ctx.scripts / "ds-verify.py"), "--dir", str(repo_py), *args],
                        capture_output=True, text=True, cwd=repo_py, env=env)
    env["KF_DS_DRIVER"] = str(ctx.scripts / "ds_verify_driver.js")
    rs = subprocess.run([ctx.kf, "ds-verify", "--dir", str(repo_rs),
                         *(ctx.args_rs if ctx.args_rs is not None else args)],
                        capture_output=True, text=True, cwd=repo_rs, env=env)
    return py, rs


def _igual(py, rs):
    assert (py.returncode, rs.returncode) == (py.returncode, py.returncode)
    assert py.stdout == rs.stdout
    assert py.stderr == rs.stderr


def _relatorio_igual(repo_py, repo_rs):
    a = (repo_py / "design" / "relatorio.json").read_bytes()
    b = (repo_rs / "design" / "relatorio.json").read_bytes()
    assert a == b


def test_sem_config_rc_2(scripts, kf, tmp_path):
    py_repo, rs_repo = _pares(tmp_path)
    py, rs = _correr(_Ctx(scripts, kf, tmp_path), [])
    assert (py.returncode, rs.returncode) == (2, 2)
    assert py.stderr == rs.stderr
    assert "erro: falta `design` {url, rotas[]} em kaizen.config.json" in py.stderr


def test_driver_sem_browser_rc_3(scripts, kf, tmp_path):
    py_repo, rs_repo = _pares(tmp_path)
    _config(py_repo)
    _config(rs_repo)
    py, rs = _correr(_Ctx(scripts, kf, tmp_path, {"KF_FAKE_SEMBROWSER": "1"}), [])
    assert (py.returncode, rs.returncode) == (3, 3)
    assert py.stderr == rs.stderr
    assert "aviso: UI não verificada (sem browser (falso))" in py.stderr
    assert not (py_repo / "design" / "relatorio.json").exists()
    assert not (rs_repo / "design" / "relatorio.json").exists()


def test_atualizar_baselines_rc_0(scripts, kf, tmp_path):
    py_repo, rs_repo = _pares(tmp_path)
    _config(py_repo)
    _config(rs_repo)
    py, rs = _correr(_Ctx(scripts, kf, tmp_path, {"KF_FAKE_PNG": str(scripts / "vermelho.png")}),
                     ["--atualizar-baselines"])
    assert (py.returncode, rs.returncode) == (0, 0)
    assert py.stdout == rs.stdout
    assert py.stdout == "ok: 3 screenshots, 0 violações axe\n"
    for bp in BPS:
        assert (py_repo / "design" / "baselines" / f"home-{bp}.png").read_bytes() == VERMELHO
        assert (rs_repo / "design" / "baselines" / f"home-{bp}.png").read_bytes() == VERMELHO
    _relatorio_igual(py_repo, rs_repo)


def test_diff_acima_limiar_rc_1(scripts, kf, tmp_path):
    py_repo, rs_repo = _pares(tmp_path)
    _config(py_repo)
    _config(rs_repo)
    _baselines(py_repo, VERMELHO)
    _baselines(rs_repo, VERMELHO)
    py, rs = _correr(_Ctx(scripts, kf, tmp_path, {"KF_FAKE_PNG": str(scripts / "verde.png")}), [])
    assert (py.returncode, rs.returncode) == (1, 1)
    assert py.stdout == rs.stdout
    for bp in BPS:
        assert f"diff visual 100.00% > 1.00% em / @{bp}" in py.stdout
    assert py.stdout.endswith("3 problema(s): 3 screenshots, 0 violações axe\n")
    _relatorio_igual(py_repo, rs_repo)


def test_sem_baseline_rc_1(scripts, kf, tmp_path):
    py_repo, rs_repo = _pares(tmp_path)
    _config(py_repo)
    _config(rs_repo)
    py, rs = _correr(_Ctx(scripts, kf, tmp_path, {"KF_FAKE_PNG": str(scripts / "vermelho.png")}), [])
    assert (py.returncode, rs.returncode) == (1, 1)
    assert py.stdout == rs.stdout
    for bp in BPS:
        assert f"sem baseline para / @{bp} (rever e usar --atualizar-baselines)" in py.stdout
    _relatorio_igual(py_repo, rs_repo)


def test_violacao_serious_rc_1(scripts, kf, tmp_path):
    py_repo, rs_repo = _pares(tmp_path)
    _config(py_repo)
    _config(rs_repo)
    viol = json.dumps([{"impact": "serious", "id": "color-contrast", "rota": "/", "nodes": 3},
                       {"impact": "minor", "id": "x", "rota": "/", "nodes": 1}])
    py, rs = _correr(_Ctx(scripts, kf, tmp_path, {"KF_FAKE_PNG": str(scripts / "vermelho.png"), "KF_FAKE_VIOL": viol}),
                     ["--atualizar-baselines"])
    assert (py.returncode, rs.returncode) == (1, 1)
    assert py.stdout == rs.stdout
    assert "a11y serious color-contrast em / (3 nós)" in py.stdout
    assert "minor" not in py.stdout
    _relatorio_igual(py_repo, rs_repo)


def test_lighthouse_ok(scripts, kf, tmp_path):
    py_repo, rs_repo = _pares(tmp_path)
    cmd = "echo '{\"categories\": {\"performance\": {\"score\": 0.9}}}'"
    _config(py_repo, {"lighthouse": {"cmd": cmd}})
    _config(rs_repo, {"lighthouse": {"cmd": cmd}})
    py, rs = _correr(_Ctx(scripts, kf, tmp_path, {"KF_FAKE_PNG": str(scripts / "vermelho.png")}),
                     ["--atualizar-baselines"])
    assert (py.returncode, rs.returncode) == (0, 0)
    assert py.stdout == rs.stdout
    rel = json.loads((py_repo / "design" / "relatorio.json").read_text())
    assert rel["performance"] == [{"rota": "/", "score": 0.9}]
    _relatorio_igual(py_repo, rs_repo)


def test_lighthouse_baixo_rc_1(scripts, kf, tmp_path):
    py_repo, rs_repo = _pares(tmp_path)
    cmd = "echo '{\"categories\": {\"performance\": {\"score\": 0.5}}}'"
    _config(py_repo, {"lighthouse": {"cmd": cmd}})
    _config(rs_repo, {"lighthouse": {"cmd": cmd}})
    py, rs = _correr(_Ctx(scripts, kf, tmp_path, {"KF_FAKE_PNG": str(scripts / "vermelho.png")}),
                     ["--atualizar-baselines"])
    assert (py.returncode, rs.returncode) == (1, 1)
    assert py.stdout == rs.stdout
    assert "performance 0.50 < 0.8 em /" in py.stdout
    _relatorio_igual(py_repo, rs_repo)


def test_sp_registo(scripts, kf, tmp_path):
    py_repo, rs_repo = _pares(tmp_path)
    _config(py_repo)
    _config(rs_repo)
    sp_py, sp_rs = py_repo / "sp.md", rs_repo / "sp.md"
    sp_py.write_text("# SP\n")
    sp_rs.write_text("# SP\n")
    py, rs = _correr(_Ctx(scripts, kf, tmp_path, {"KF_FAKE_PNG": str(scripts / "vermelho.png")},
                          args_rs=["--atualizar-baselines", "--sp", str(sp_rs)]),
                     ["--atualizar-baselines", "--sp", str(sp_py)])
    py2, rs2 = _correr(_Ctx(scripts, kf, tmp_path, {"KF_FAKE_PNG": str(scripts / "vermelho.png")},
                            args_rs=["--sp", str(sp_rs)]),
                       ["--sp", str(sp_py)])
    assert (py.returncode, rs.returncode) == (0, 0)
    assert (py2.returncode, rs2.returncode) == (0, 0)
    ts = r"\d{4}-\d{2}-\d{2} \d{2}:\d{2}"
    a = re.sub(ts, "TS", sp_py.read_text())
    b = re.sub(ts, "TS", sp_rs.read_text())
    assert a == b
    assert "## Design" in a
    assert "- ds-verify TS: baselines atualizadas (3 screenshots) por flag explícita" in a
    assert "- ds-verify TS: verde" in a


def test_prova_copia(scripts, kf, tmp_path):
    py_repo, rs_repo = _pares(tmp_path)
    _config(py_repo)
    _config(rs_repo)
    prova_py, prova_rs = py_repo / "prova", rs_repo / "prova"
    py, rs = _correr(_Ctx(scripts, kf, tmp_path, {"KF_FAKE_PNG": str(scripts / "vermelho.png")},
                          args_rs=["--atualizar-baselines", "--prova", str(prova_rs)]),
                     ["--atualizar-baselines", "--prova", str(prova_py)])
    assert (py.returncode, rs.returncode) == (0, 0)
    assert (prova_py / "relatorio.json").read_bytes() == (prova_rs / "relatorio.json").read_bytes()
    nomes = sorted(p.name for p in prova_py.iterdir())
    assert nomes == sorted(p.name for p in prova_rs.iterdir())
    assert nomes == ["home-md.png", "home-sm.png", "home-xl.png", "relatorio.json"]
