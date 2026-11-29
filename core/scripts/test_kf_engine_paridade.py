"""Paridade `kaizen_engine`/`sp_leitura.frontmatter` vs `kf engine` em casos de borda."""
import json
import subprocess
import sys
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import kaizen_engine  # noqa: E402
from test_parity import ROOT, _kf_bin  # noqa: E402

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")

TEXTOS = {
    "simples": "---\na: 1\nb: x\n---\ncorpo\n",
    "crlf": "---\r\na: 1\r\nl: [a, b]\r\n---\r\ncorpo\r\n",
    "vt": "---\na: x\x0by: 2\n---\n",
    "u2028": "---\na: x y: 2\n---\n",
    "comentario_aspas": '---\na: "x" # c\nb: \'y\'\nc: #so comentario\n---\n',
    "campo_em_falta": "---\na:\nb\n: v\n---\n",
    "lista_vazia": "---\nl: []\nm: [ , a,, b ]\n---\n",
    "sem_frontmatter": "corpo\n",
    "vazio": "",
    "sem_fecho": "---\na: 1\nb: 2\n",
    "espaco_inicial": "  ---\na: 1\n---\n",
    "dois_pontos": "---\nurl: http://x:80/y\n---\n",
}


def _kf(cmd, texto, tmp_path, valor=None):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado")
    f = tmp_path / "in.md"
    f.write_bytes(texto.encode("utf-8"))
    args = [kf, "engine", cmd, "--file", str(f), "--json"]
    if valor is not None:
        args = [kf, "engine", cmd, "--valor", valor, "--json"]
    r = subprocess.run(args, capture_output=True, text=True, check=True)
    return json.loads(r.stdout)["valor"]


@pytest.mark.parametrize("nome", sorted(TEXTOS))
def test_frontmatter(nome, tmp_path):
    t = TEXTOS[nome]
    assert _kf("frontmatter", t, tmp_path) == kaizen_engine.parse_frontmatter(t)


@pytest.mark.parametrize("nome", sorted(TEXTOS))
def test_frontmatter_lines(nome, tmp_path):
    t = TEXTOS[nome]
    assert _kf("frontmatter-lines", t, tmp_path) == kaizen_engine.frontmatter_lines(t)


@pytest.mark.parametrize("valor", ["[a, b]", "[]", "", "a,b", " [ , a,, b ] ", "x"])
def test_list(valor, tmp_path):
    assert _kf("list", "", tmp_path, valor) == kaizen_engine.parse_list(valor)


@pytest.mark.parametrize("valor", ["a; b", "", ";;", " x ;y; ", "solo"])
def test_permitir(valor, tmp_path):
    assert _kf("permitir", "", tmp_path, valor) == kaizen_engine.parse_permitir(valor)
