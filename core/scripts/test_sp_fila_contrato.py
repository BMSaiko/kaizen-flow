"""Paridade do contrato JSON v1 do sp-fila: Python puro vs `kf sp-fila`, mesmas fixtures (`fixtures/sp-fila/*.json`).

Uso: python -m pytest core/scripts/test_sp_fila_contrato.py -q
rc: pytest. O lado `kf` salta sem binário (localmente); no CI o binário existe.
"""
import json
import subprocess
import sys
from datetime import date, datetime
from pathlib import Path
from types import SimpleNamespace

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kf_ponte  # noqa: E402
import sp_fila_estado  # noqa: E402
import sp_fila_plano  # noqa: E402
import sp_fila_relatorio  # noqa: E402

FIXTURES = sorted((Path(__file__).parent / "fixtures" / "sp-fila").glob("*.json"))


def _sp(d):
    return SimpleNamespace(slug=d["slug"], project=d["project"], priority=d["priority"], status=d["status"], kind=d["kind"],
                           parent=d["parent"], depends_on=d["depends_on"], path=Path(d["arquivo"]),
                           created=date.fromisoformat(d["created"]) if d["created"] else None)


def _fm(d):
    fm = {k: v for k, v in d["fm"].items() if k not in ("gates",) and v is not None}
    if d["fm"].get("gates"):
        fm["gates"] = [{"cmd": "x"}]
    return fm


def _python(cmd, e, monkeypatch, tmp_path):
    """Saída do Python puro no mesmo formato da resposta de `kf` (sem `v`)."""
    if cmd == "plano":
        monkeypatch.setattr(sp_fila_plano, "USER", e.get("user", ""))
        monkeypatch.setattr(sp_fila_plano.sp_aprovacao, "por_aprovar", lambda fm: fm.get("_pa", False))
        items = []
        for d in e["items"]:
            fm = _fm(d)
            fm["_pa"] = d["por_aprovar"]
            items.append((_sp(d), fm))
        fila, excl = sp_fila_plano._plan_py(items, e.get("maximo"), None if e.get("so") is None else set(e["so"]), set(e.get("por_commitar", [])))
        return {"fila": [s.slug for s in fila], "excluidos": [list(x) for x in excl], "texto": sp_fila_plano.render_plan(fila, excl)}
    if cmd == "limite":
        if e["modo"] == "falhas":
            return {"motivo": sp_fila_plano._falhas_py(e["estado"])}
        return {"motivo": sp_fila_plano._limite_paralelo_py(e["estado"], datetime.fromisoformat(e["agora"]))}
    if cmd == "estado-migrar":
        return {"estado": sp_fila_estado._migrar_py(dict(e["estado"]))}
    agora, tipo = datetime.fromisoformat(e["agora"]) if "agora" in e else None, e["tipo"]
    if tipo == "gastos":
        return {"texto": sp_fila_relatorio._render_gastos_py(e["estado"], e.get("custos", {}))}
    fila = [SimpleNamespace(slug=s) for s in e["fila"]]
    if tipo == "progresso":
        mae = tmp_path / "mae.md"
        mae.write_text("", encoding="utf-8")
        monkeypatch.setattr(sp_fila_relatorio.kf_ponte, "ativo", lambda _c: False)
        sp_fila_relatorio.progresso(mae, e["estado"], fila, e["motivo"], agora)
        return {"texto": mae.read_text(encoding="utf-8")}
    sps = {s: tuple(v) for s, v in e.get("sps", {}).items()}
    return {"texto": sp_fila_relatorio._texto_relatorio_py(e["estado"], fila, [tuple(x) for x in e["excluidos"]], e["motivo"], agora,
                                                          e.get("custos"), sps, e["commits"])}


def _kf(cmd, e):
    kf = kf_ponte.kf_bin()
    if not kf:
        pytest.skip("binário kf ausente (cargo build --release)")
    r = subprocess.run([kf, "sp-fila", cmd], input=json.dumps({"v": 1, **e}), capture_output=True, text=True, encoding="utf-8")
    return r.returncode, json.loads(r.stdout) if r.stdout else None


@pytest.mark.parametrize("caminho", FIXTURES, ids=lambda p: p.stem)
def test_paridade(caminho, monkeypatch, tmp_path):
    f = json.loads(caminho.read_text(encoding="utf-8"))
    esperado = _python(f["cmd"], f["entrada"], monkeypatch, tmp_path)
    rc, obtido = _kf("relatorio" if f["cmd"] == "relatorio" else f["cmd"], f["entrada"])
    assert rc == 0
    assert obtido.pop("v") == 1
    assert json.dumps(obtido, ensure_ascii=False) == json.dumps(esperado, ensure_ascii=False)


@pytest.mark.parametrize("entrada", [b"", b"{", b'{"v": 2}'])
def test_rc_e_erro_em_entrada_invalida(entrada):
    kf = kf_ponte.kf_bin()
    if not kf:
        pytest.skip("binário kf ausente")
    r = subprocess.run([kf, "sp-fila", "plano"], input=entrada, capture_output=True)
    assert r.returncode == 2
    assert r.stdout == b""


def test_subcomando_desconhecido():
    kf = kf_ponte.kf_bin()
    if not kf:
        pytest.skip("binário kf ausente")
    r = subprocess.run([kf, "sp-fila", "nada"], input=b'{"v": 1}', capture_output=True)
    assert r.returncode == 2
