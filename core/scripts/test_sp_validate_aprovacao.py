"""Testes do validador de SP novo (decisões, gates, esboço)."""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kaizen_engine  # noqa: E402

sp_validate = kaizen_engine.load("sp-validate")


def _texto(extra=""):
    return (
        "---\nstatus: TODO\ncreated: 2026-11-13T00:00:00Z\nupdated: 2026-11-13T00:00:00Z\nphase: SP\nslug: s\n"
        "date: 2026-11-13\nproject: p\npriority: P1\nmodo: auto\ngates:\n  - cmd: echo ok\n" + extra + "---\n"
        + "".join(f"## {n}. {t}\ncorpo\n\n" for n, t in sp_validate.SECTION_NAMES.items())
    )


def test_validate_exige_decisoes_e_gates_em_sp_novo():
    erros = sp_validate.validate(_texto())
    assert any("Decisões" in e for e in erros)
    ok = sp_validate.validate(_texto() + "## Decisões\n- uma decisão\n")
    assert not any("Decisões" in e for e in ok)


def test_validate_sp_sem_gates_falha_mesmo_manual():
    texto = _texto().replace("modo: auto", "modo: manual").replace("gates:\n  - cmd: echo ok\n", "") + "## Decisões\n- x\n"
    assert any("gate" in e for e in sp_validate.validate(texto))


def test_validate_origem_dispensa_decisoes():
    assert not any("Decisões" in e for e in sp_validate.validate(_texto("origem: auditar:x\n")))


def test_validate_sp_antigo_dispensa_decisoes():
    antigo = _texto().replace("date: 2026-11-13", "date: 2026-11-12")
    assert not any("Decisões" in e for e in sp_validate.validate(antigo))


def test_validate_ui_exige_esboco():
    base = _texto("ui: sim\n") + "## Decisões\n- x\n"
    assert any("Esboço" in e for e in sp_validate.validate(base))
    assert not any("Esboço" in e for e in sp_validate.validate(base + "## Esboço\n+--+\n"))


CORPO8 = "\n".join(f"## {n}. Secção\ntexto {n}\n" for n in range(1, 9))
