"""Paridade `sp-resumo.py` vs `kf sp-resumo`: texto e rc sobre SPs em tmp (--root explícito)."""
import subprocess
import sys
import tempfile
from pathlib import Path

import pytest

from test_parity import ROOT, _kf_bin

HERE = Path(__file__).resolve().parent
PY = [sys.executable, "-I", str(HERE / "sp-resumo.py")]

pytestmark = pytest.mark.skipif(not (ROOT / "package.json").is_file(), reason="layout do kaizen-flow ausente")

CORPO = """# Super Prompt - x

## 1. Role
Dono do processo de criação.

## 2. Context
- contexto

## 3. Objective (single sentence)
Fazer do nascimento do SP o único portão humano.

## 4. Success criteria (verifiable)
1. algo verificável

## 5. Constraints / invariants
- Trabalhar numa worktree.
- Stdlib apenas.

## 6. Seams (public interfaces to test / change)
- scripts/x.py

## 7. Steps (numbered, ordered)
1. Testes vermelhos.
2. Implementar.

## 8. Done-when
Critérios verificados.

## Decisões
- Sem grill não há SP.
- Fora de âmbito: mudar as 8 secções.
"""


def sp(slug, extra="", corpo=CORPO, **o):
    folder, parent, kind = o.get("folder", "TODO"), o.get("parent"), o.get("kind")
    proj, crlf, nome = o.get("proj", "proj"), o.get("crlf", False), o.get("nome")
    fm = ["---", f"status: {folder}", "created: 2026-11-13T00:00:00Z", "updated: 2026-11-13T00:00:00Z", "phase: SP",
          f"slug: {slug}", "date: 2026-11-13", f"project: {proj}", "priority: P1", "modo: auto",
          "commit: auto", "push: auto", "pr: auto", "gates:", "  - cmd: python -m pytest -q"]
    if parent:
        fm.append(f"parent: {parent}")
    if kind:
        fm.append(f"kind: {kind}")
    texto = "\n".join(fm) + ("\n" + extra if extra else "") + "\n---\n" + corpo
    if crlf:
        texto = texto.replace("\n", "\r\n")
    return f"{proj}/sp/{folder}/{nome or slug}.md", texto


LONGO = "\n".join(f"- passo {i}" for i in range(60))
LARGO = "- " + "palavra " * 30
MAE = [sp("mae", kind="program"), sp("f1", parent="mae"), sp("f2", parent="mae", extra="depends_on: [f1]")]

# nome: (ficheiros, args)
CASOS = {
    "01-completo": ([sp("x")], ["x"]),
    "02-mae-filhos": (MAE, ["mae"]),
    "03-ui-sim": ([sp("x", extra="ui: sim", corpo=CORPO + "\n## Esboço\n- caixa A\n- caixa B\n")], ["x"]),
    "04-fora-de-escopo": ([sp("x", extra="fora_de_escopo: tudo o resto")], ["x"]),
    "05-sem-objetivo": ([sp("x", corpo=CORPO.replace("Fazer do nascimento do SP o único portão humano.", ""))], ["x"]),
    "06-muitas-linhas": ([sp("x", corpo=CORPO.replace("1. Testes vermelhos.\n2. Implementar.", LONGO).replace("- Stdlib apenas.", LONGO))], ["x"]),
    "07-linhas-largas": ([sp("x", corpo=CORPO.replace("- contexto", LARGO).replace("Dono do processo de criação.", LARGO).replace("- Stdlib apenas.", LARGO))], ["x"]),
    "08-nao-encontrado": ([sp("x")], ["nada"]),
    "09-ambiguo": ([sp("x", proj="a"), sp("x", proj="b")], ["x"]),
    "10-ambiguo-com-project": ([sp("x", proj="a"), sp("x", proj="b")], ["x", "--project", "b"]),
    "11-fragmento": ([sp("kaizenflow-folhas-sp")], ["folhas"]),
    "12-fragmento-ambiguo": ([sp("kaizenflow-folhas-a"), sp("kaizenflow-folhas-b")], ["folhas"]),
    "13-nome-com-data-md": ([sp("x-meu-sp")], ["x-meu-sp-2026-11-13.md"]),
    "14-caminho-md": ([sp("x")], ["proj/sp/TODO/x.md"]),
    "15-crlf": ([sp("x", crlf=True)], ["x"]),
    "16-unicode": ([sp("x", corpo=CORPO.replace("criação", "ação ÇÃO ü ✓"))], ["x"]),
    "17-sem-fora-de-ambito": ([sp("x", corpo=CORPO.replace("- Fora de âmbito: mudar as 8 secções.\n", ""))], ["x"]),
    "18-sem-slug": ([sp("x")], []),
    "19-opcao-invalida": ([sp("x")], ["x", "--zzz"]),
    "20-doing-e-done": ([sp("x", folder="Doing"), sp("y", folder="Done")], ["y"]),
    "21-mae-sem-filhos": ([sp("m", kind="program")], ["m"]),
    "22-sem-destino": ([(sp("x")[0], "".join(l + "\n" for l in sp("x")[1].splitlines() if not l.startswith(("commit:", "push:", "pr:", "modo:"))))], ["x"]),
}


def _correr(cmd, ficheiros, args):
    with tempfile.TemporaryDirectory(prefix="kf-resumo-") as tmp:
        d = Path(tmp)
        for rel, texto in ficheiros:
            f = d / rel
            f.parent.mkdir(parents=True, exist_ok=True)
            f.write_bytes(texto.encode("utf-8"))
        r = subprocess.run([*cmd, *args, "--root", str(d)], capture_output=True)
        norm = lambda b: b.decode("utf-8", "replace").replace(str(d), "<raiz>")  # noqa: E731
        return r.returncode, norm(r.stdout), norm(r.stderr)


def test_casos_suficientes():
    assert len(CASOS) >= 15


def test_py_vs_kf_real():
    kf = _kf_bin()
    if not kf:
        pytest.skip("binário kf não compilado (cargo build --manifest-path rust/Cargo.toml)")
    for nome, (ficheiros, args) in CASOS.items():
        py = _correr(PY, ficheiros, args)
        rs = _correr([kf, "sp-resumo"], ficheiros, args)
        assert py == rs, nome
