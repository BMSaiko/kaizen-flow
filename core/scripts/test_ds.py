"""Testes de ds_core.py (contraste WCAG; biblioteca importada por ds-verify.py).

Os comandos ds-init/validate/lint/export vivem em `kf-ds` (paridade congelada em `rust/kf/tests/golden_ds.rs`).

Uso: python -m pytest scripts/test_ds.py -q
rc: o do pytest
"""
from pathlib import Path

import pytest

from kaizen_loader import load_path

AQUI = Path(__file__).resolve().parent
ds_core = load_path(AQUI / "ds_core.py", "ds_core")


# --- contraste -----------------------------------------------------------------

def test_contraste_preto_branco_e_21():
    assert ds_core.contraste("#000", "#ffffff") == pytest.approx(21.0)


def test_contraste_e_simetrico_e_igual_a_1_para_a_mesma_cor():
    assert ds_core.contraste("#2563eb", "#ffffff") == pytest.approx(ds_core.contraste("#ffffff", "#2563eb"))
    assert ds_core.contraste("#777777", "#777777") == pytest.approx(1.0)


def test_contraste_valor_de_referencia_wcag():
    # #767676 sobre branco é o limite clássico de 4.54:1
    assert ds_core.contraste("#767676", "#fff") == pytest.approx(4.54, abs=0.01)
