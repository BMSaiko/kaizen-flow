"""Testes de scripts/sp-metricas.py (e2e em diretório temporário)."""
import sys
from pathlib import Path
from kaizen_engine import load_path  # noqa: E402

load_path(Path(__file__).parent / "sp-metricas.py", "sp_metricas", fresh=True)
sp_metricas = sys.modules["sp_metricas"]


from functools import partial
from conftest import criar_sp

make_sp = partial(criar_sp, rel="atlas/sp/Doing", status="Doing", project="atlas",
                  body="# corpo\n- reflect: sem patch\n- reflect: patch x\n")


def test_linha_tem_horas_custo_reflects_e_gates(tmp_path):
    sp = make_sp(tmp_path, slug="abc", extra="gates_tentativas: 1\n")
    sp.write_text(sp.read_text(encoding="utf-8").replace("updated: 2026-10-01T10:00:00Z", "updated: 2026-10-01T12:30:00Z"),
                  encoding="utf-8")
    row = sp_metricas.linha(sp, {"abc": 1.5})
    assert row == "| 2026-10-01 | atlas | abc | 2.5 | 1.50 | 2 | sim |\n"


def test_registar_acrescenta_linha_uma_so_vez(tmp_path):
    (tmp_path / "knowledge/infra/reports").mkdir(parents=True)
    sp = make_sp(tmp_path, slug="abc")
    assert sp_metricas.registar(tmp_path, sp, custos={"abc": 0.25}) is not None
    sp_metricas.registar(tmp_path, sp, custos={"abc": 0.25})
    out = (tmp_path / sp_metricas.REL).read_text(encoding="utf-8")
    assert out.startswith("# Métricas por SP")
    assert out.count("| abc |") == 1 and "| 0.25 |" in out


def test_sem_pasta_de_relatorios_e_noop(tmp_path):
    sp = make_sp(tmp_path, slug="abc")
    assert sp_metricas.registar(tmp_path, sp, custos={}) is None


def test_uso_imprime_em_consola_cp1252(tmp_path):
    import os
    import subprocess
    env = {**os.environ, "PYTHONIOENCODING": "cp1252"}
    env.pop("PYTHONUTF8", None)
    script = Path(__file__).resolve().parent / "sp-metricas.py"
    r = subprocess.run([sys.executable, "-I", str(script)], capture_output=True, env=env)
    assert r.returncode == 2, r.stderr
    assert b"UnicodeEncodeError" not in r.stderr


TABELA = "| d | p | a | 1 | 1.00 | 1 | n/d |\n| d | p | b | 1 | 3.00 | 1 | n/d |\n| d | p | c | 1 | 0.00 | 1 | n/d |\n"


def test_reflect_mostra_custo_mediana_sem_aviso(tmp_path):
    out = sp_metricas.reflect("novo", {"novo": 2.0}, TABELA)
    assert out[0].startswith("custo novo: 2.00 USD")
    assert "mediana dos anteriores: 2.00 USD (n=2)" in out[1]
    assert len(out) == 2


def test_reflect_avisa_a_2x_e_custo_sem_transcripts_e_traco(tmp_path):
    assert any(l.startswith("AVISO") for l in sp_metricas.reflect("novo", {"novo": 4.0}, TABELA))
    out = sp_metricas.reflect("novo", {}, TABELA)
    assert out[0].startswith("custo novo: -") and len(out) == 2


def test_frontmatter_sem_binario_falha(monkeypatch):
    monkeypatch.delenv("KF_BIN", raising=False)
    monkeypatch.setattr(sp_metricas.shutil, "which", lambda _n: None)
    try:
        sp_metricas._frontmatter("x.md")
    except RuntimeError as e:
        assert "kf binary not found" in str(e)
    else:
        raise AssertionError("expected RuntimeError")


def test_frontmatter_rc_nao_zero_falha(monkeypatch, tmp_path):
    monkeypatch.setenv("KF_BIN", "/bin/false")
    try:
        sp_metricas._frontmatter(tmp_path / "x.md")
    except RuntimeError as e:
        assert "rc=1" in str(e)
    else:
        raise AssertionError("expected RuntimeError")


def test_reflect_com_ficheiro_usa_slug_do_frontmatter(monkeypatch, tmp_path):
    f = tmp_path / "novo-2026-01-01.md"
    f.write_text("---\nslug: novo\n---\n", encoding="utf-8")
    monkeypatch.setattr(sp_metricas, "_frontmatter", lambda _p: {"slug": "novo"})
    out = sp_metricas.reflect(str(f), {"novo": 2.0}, TABELA)
    assert out[0].startswith("custo novo: 2.00 USD")
