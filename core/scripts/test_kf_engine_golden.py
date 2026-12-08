"""Golden do `kf engine`: a matriz de paridade com o `kaizen_engine` congelada antes da remoção do motor.

Os 118 casos em `fixtures/golden-kf-engine/` foram gerados com o `kaizen_engine` vivo e verificados
contra `kf engine` no gerador. Para recongelar: reconstruir os casos e congelar
`parity.conteudo_golden([kf, "engine"], caso)` por caso; a matriz de entrada está no histórico do git, no teste de paridade py-vs-`kf` que a definia e saiu com o motor.
"""
from pathlib import Path

import parity
import pytest
from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
FIX = HERE / "fixtures" / "golden-kf-engine"
GRUPOS = ["frontmatter-lines", "frontmatter", "campos", "bloco", "seccao", "list", "permitir", "autorizacoes", "precisa", "relocate"]
CONTAGENS = {"frontmatter": 12, "frontmatter-lines": 12, "campos": 12, "bloco": 12, "seccao": 10, "list": 6,
           "permitir": 5, "autorizacoes": 24, "precisa": 24, "relocate": 1}

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")


def _casos() -> list[dict]:
    return parity.load_cases([FIX])


def _grupo(nome: str) -> str:
    resto = nome.split("-", 1)[1]
    return max((g for g in GRUPOS if resto == g or resto.startswith(g + "-")), key=len)


def test_matriz_completa_e_sem_nomes_repetidos():
    nomes = [c["name"] for c in _casos()]
    assert len(nomes) == 118
    assert len(set(nomes)) == len(nomes)
    assert {_grupo(x) for x in nomes} == set(GRUPOS)


@pytest.mark.parametrize("grupo", GRUPOS)
def test_grupo_congela_a_matriz(grupo):
    nomes = [c["name"] for c in _casos() if _grupo(c["name"]) == grupo]
    assert len(nomes) == CONTAGENS[grupo], nomes
    assert len(set(nomes)) == len(nomes), nomes


@pytest.mark.parametrize("grupo", GRUPOS)
def test_kf_engine_reproduz_o_golden(grupo):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado")
    casos = [c for c in _casos() if _grupo(c["name"]) == grupo]
    assert casos, grupo
    for c in casos:
        assert parity.run_golden(c, [kf, "engine"]) == "", c["name"]
        assert c["golden"]["stdout"] != "", c["name"]


def test_golden_tem_o_envelope_completo():
    for c in _casos():
        assert set(c) >= {"name", "args", "files", "golden"}, c["name"]
        assert set(c["golden"]) == {"rc", "stdout", "ficheiros"}, c["name"]
        assert c["args"][0] in GRUPOS, c["name"]


def test_relocate_move_o_ficheiro_no_golden():
    caso = next(c for c in _casos() if _grupo(c["name"]) == "relocate")
    assert caso["golden"]["ficheiros"] == {"x/b.md": "74"}
    assert "a.md" not in caso["golden"]["ficheiros"]
