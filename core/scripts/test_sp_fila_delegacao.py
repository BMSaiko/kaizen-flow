"""Ramos de delegação do sp-fila para `kf` com um `kf_ponte.chamar` simulado (sem binário): resposta usada, resposta inválida → Python.

Uso: python -m pytest core/scripts/test_sp_fila_delegacao.py -q
rc: pytest.
"""
import runpy
import sys
from datetime import datetime
from pathlib import Path
from types import SimpleNamespace

import pytest

sys.path.insert(0, str(Path(__file__).parent))
import kf_ponte  # noqa: E402
import sp_fila_estado  # noqa: E402
import sp_fila_plano  # noqa: E402
import sp_fila_relatorio  # noqa: E402

AGORA = datetime(2026, 11, 28, 10, 0)
ESTADO = {"feitos": ["a"], "falhados": [], "inicio": "2026-11-28T09:00:00", "sessoes": {}}


def _ponte(monkeypatch, resposta):
    chamadas = []

    def falso(cmd, dados, *a, **k):
        chamadas.append((cmd, dados))
        return resposta

    for mod in (sp_fila_plano, sp_fila_estado, sp_fila_relatorio):
        monkeypatch.setattr(mod.kf_ponte, "chamar", falso)
    return chamadas


def test_migrar_usa_resposta_do_kf(monkeypatch):
    ch = _ponte(monkeypatch, {"estado": {"sessoes": {"x": {}}}})
    e = {"lancado": "x"}
    assert sp_fila_estado.migrar(e) is e and e == {"sessoes": {"x": {}}}
    assert ch[0][0] == ["sp-fila", "estado-migrar"]


def test_plan_usa_resposta_do_kf(monkeypatch):
    ch = _ponte(monkeypatch, {"fila": ["b", "a"], "excluidos": [["c", "motivo"]]})
    a, b = SimpleNamespace(slug="a"), SimpleNamespace(slug="b")
    monkeypatch.setattr(sp_fila_plano, "_item_json", lambda sp, fm: {"slug": sp.slug})
    fila, excl = sp_fila_plano.plan([(a, {}), (b, {})])
    assert fila == [b, a] and excl == [("c", "motivo")] and ch[0][0] == ["sp-fila", "plano"]


def test_plan_resposta_com_slug_desconhecido_cai_no_python(monkeypatch):
    _ponte(monkeypatch, {"fila": ["zzz"], "excluidos": []})
    monkeypatch.setattr(sp_fila_plano, "_item_json", lambda sp, fm: {})
    monkeypatch.setattr(sp_fila_plano, "_plan_py", lambda *a: ("py", []))
    assert sp_fila_plano.plan([(SimpleNamespace(slug="a"), {})]) == ("py", [])


def test_limites_usam_resposta_do_kf(monkeypatch):
    ch = _ponte(monkeypatch, {"motivo": "parar já"})
    assert sp_fila_plano.falhas(ESTADO) == "parar já"
    assert sp_fila_plano.limite_paralelo(ESTADO, AGORA) == "parar já"
    assert [c[1]["modo"] for c in ch] == ["falhas", "paralelo"]


def test_render_gastos_usa_texto_do_kf(monkeypatch):
    _ponte(monkeypatch, {"texto": "gastos kf"})
    assert sp_fila_relatorio.render_gastos(ESTADO, {}) == "gastos kf"


def test_relatorio_e_progresso_usam_texto_do_kf(monkeypatch, tmp_path):
    ch = _ponte(monkeypatch, {"texto": "texto kf\n"})
    monkeypatch.setattr(sp_fila_relatorio, "commits_desde", lambda inicio, run: [])
    p = sp_fila_relatorio.relatorio(ESTADO, [], [], "fim", tmp_path / "rel", None, AGORA)
    assert p.read_text(encoding="utf-8") == "texto kf\n"
    mae = tmp_path / "mae.md"
    mae.write_text("# mae\n", encoding="utf-8")
    sp_fila_relatorio.progresso(mae, ESTADO, [], "fim", AGORA)
    assert mae.read_text(encoding="utf-8") == "# mae\ntexto kf\n"
    assert [c[1]["tipo"] for c in ch] == ["relatorio", "progresso"]


def test_kf_ponte_main_recusa_execucao_direta(capsys):
    with pytest.raises(SystemExit) as e:
        runpy.run_path(kf_ponte.__file__, run_name="__main__")
    assert e.value.code == 2 and "sem execução direta" in capsys.readouterr().err
