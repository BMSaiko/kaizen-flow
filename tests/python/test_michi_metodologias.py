"""Guarda das regras de spike, walking skeleton e Definition of Ready nas skills do michi."""
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
SK = ROOT / "core" / "skills"


def _ler(*partes):
    return (SK.joinpath(*partes)).read_text(encoding="utf-8")


def test_dor_no_grill_bloqueia_e_skip_regista_assuncoes():
    t = _ler("grill-me", "SKILL.md")
    assert "Definition of Ready" in t and "gate executável" in t
    assert "o SP não passa ao DP" in t
    assert "skip grill" in t and "Assunções" in t


def test_spike_documentado_e_ligado():
    ref = _ler("michi", "references", "michi-spike.md")
    assert "spike: incerto" in ref and "max_requests" in ref and "GO" in ref and "NO-GO" in ref
    assert "michi-ciclo.md" in _ler("michi", "SKILL.md")
    assert "michi-spike.md" in _ler("michi", "references", "michi-ciclo.md")
    assert "michi-spike.md" in _ler("grill-me", "SKILL.md")


def test_skeleton_no_dp():
    t = _ler("dp", "SKILL.md")
    assert "walking skeleton" in t and "plan-validate" in t
