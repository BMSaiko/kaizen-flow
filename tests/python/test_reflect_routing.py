from pathlib import Path

import pytest

REFLECT_DIR = Path(__file__).resolve().parents[2] / "core" / "skills" / "reflect"
SKILL = REFLECT_DIR / "SKILL.md"
TEMPLATE = REFLECT_DIR / "references" / "reflect-template.md"
OLD_CLOSE = "Apply which? (A/B/C/none)"


def read(path: Path) -> str:
    assert path.exists(), f"falta {path}"
    return path.read_text(encoding="utf-8")


def test_skill_tem_criterio_explicito():
    text = read(SKILL).lower()
    assert "crítico" in text
    assert "quickfix" in text
    assert "ambíguo" in text


def test_skill_tem_routing_aplicar_ja_vs_backlog():
    text = read(SKILL).lower()
    assert "aplicar já" in text
    assert "improvement-backlog" in text


def test_skill_sem_fecho_antigo():
    assert OLD_CLOSE not in read(SKILL)


def test_template_sem_fecho_antigo():
    assert OLD_CLOSE not in read(TEMPLATE)


def test_template_tem_routing():
    text = read(TEMPLATE).lower()
    assert "quickfix" in text
    assert "improvement-backlog" in text


@pytest.mark.parametrize("path", [SKILL, TEMPLATE])
def test_ficheiros_existem(path):
    assert path.exists()
