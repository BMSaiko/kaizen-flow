"""Paridade `kaizen_engine`/`sp_leitura.frontmatter` vs `kf engine` em casos de borda."""
import json
import subprocess
import sys
from pathlib import Path

import pytest

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import kaizen_engine  # noqa: E402
import sp_leitura  # noqa: E402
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


@pytest.mark.parametrize("nome", sorted(TEXTOS))
def test_campos(nome, tmp_path):
    t = TEXTOS[nome]
    assert _kf("campos", t, tmp_path) == sp_leitura.campos(t)


@pytest.mark.parametrize("nome", sorted(TEXTOS))
def test_bloco(nome, tmp_path):
    t = TEXTOS[nome]
    assert _kf("bloco", t, tmp_path) == sp_leitura.bloco(t)


SECCOES = "# T\n\n## 4. Criterios\n- a\n\n## Progresso\nfeito\n##x\n## Fim"


@pytest.mark.parametrize("titulo", ["4.", "Progresso", "progresso", "Fim", "Nada"])
@pytest.mark.parametrize("caixa", [True, False])
def test_seccao(titulo, caixa, tmp_path):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado")
    f = tmp_path / "s.md"
    f.write_text(SECCOES, encoding="utf-8")
    args = [kf, "engine", "seccao", "--file", str(f), "--titulo", titulo, "--json"] + ([] if caixa else ["--ignorar-caixa"])
    got = json.loads(subprocess.run(args, capture_output=True, text=True, check=True).stdout)["valor"]
    assert got == sp_leitura.seccao(SECCOES, titulo, maiusculas=caixa)


@pytest.mark.parametrize("valor", ["[a, b]", "[]", "", "a,b", " [ , a,, b ] ", "x"])
def test_list(valor, tmp_path):
    assert _kf("list", "", tmp_path, valor) == kaizen_engine.parse_list(valor)


@pytest.mark.parametrize("valor", ["a; b", "", ";;", " x ;y; ", "solo"])
def test_permitir(valor, tmp_path):
    assert _kf("permitir", "", tmp_path, valor) == kaizen_engine.parse_permitir(valor)


METODOS_CFG = ["worktree-pr", "worktree-merge", "direto", None]
SPS = {
    "vazio": "---\nslug: x\n---\n",
    "commit_nunca": "---\ncommit: nunca\nmerge: auto\n---\n",
    "tudo_auto": "---\ncommit: auto\npush: auto\npr: auto\nmerge: auto\npermitir: ls; cargo test\n---\n",
}


def _repo(tmp_path, metodo):
    repo = tmp_path / "repo"
    repo.mkdir(exist_ok=True)
    cfg = repo / "kaizen.config.json"
    if metodo:
        cfg.write_text(json.dumps({"desenvolvimento": {"metodo": metodo}}))
    elif cfg.exists():
        cfg.unlink()
    return repo


def _kf_args(cmd, sp, tmp_path, extra):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado")
    f = tmp_path / "sp.md"
    f.write_bytes(sp.encode("utf-8"))
    r = subprocess.run([kf, "engine", cmd, "--file", str(f), *extra, "--json"], capture_output=True, text=True, check=True)
    return json.loads(r.stdout)["valor"]


@pytest.mark.parametrize("metodo", METODOS_CFG)
@pytest.mark.parametrize("ramo", ["main", "agent/x"])
@pytest.mark.parametrize("nome", sorted(SPS))
def test_autorizacoes(nome, ramo, metodo, tmp_path):
    repo = _repo(tmp_path, metodo)
    fm = kaizen_engine.parse_frontmatter(SPS[nome])
    esperado = kaizen_engine.autorizacoes(fm, repo, ramo)
    assert _kf_args("autorizacoes", SPS[nome], tmp_path, ["--repo", str(repo), "--ramo", ramo]) == esperado


@pytest.mark.parametrize("acao", ["commit", "push", "pr", "merge", "ls", " cargo test ", "rm -rf x", "git push --force"])
@pytest.mark.parametrize("nome", sorted(SPS))
def test_precisa(nome, acao, tmp_path):
    fm = kaizen_engine.parse_frontmatter(SPS[nome])
    assert _kf_args("precisa", SPS[nome], tmp_path, ["--acao", acao]) == kaizen_engine.precisa_perguntar(fm, acao)


def test_relocate(tmp_path):
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado")
    a, b = tmp_path / "a.md", tmp_path / "x" / "b.md"
    a.write_text("t")
    subprocess.run([kf, "engine", "relocate", "--src", str(a), "--dst", str(b), "--json"], check=True, capture_output=True)
    assert b.read_text() == "t" and not a.exists()
