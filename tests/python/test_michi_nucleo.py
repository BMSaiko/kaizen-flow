"""Testes do núcleo da skill michi: orquestrador fino (tabela fase -> skill -> gate)."""
import os
import re
from pathlib import Path

ROOT = Path(os.environ.get("MICHI_ROOT", Path(__file__).resolve().parent.parent.parent))
SKILLS = ROOT / "core" / "skills"
SKILL = SKILLS / "michi" / "SKILL.md"
REFS = SKILLS / "michi" / "references"
FASES = ["grill-me", "dr", "dp", "da", "auditar", "kf-ship", "report", "reflect", "commit"]
SKIP = ["skip <fase>", "go to DA"]


def texto():
    return SKILL.read_text(encoding="utf-8")


def ciclo():
    return (REFS / "michi-ciclo.md").read_text(encoding="utf-8")


def test_tamanho_max_6kb():
    assert len(SKILL.read_bytes()) <= 6 * 1024


def test_tabela_fases_tem_todas_as_skills():
    t = ciclo()
    for s in FASES:
        assert re.search(rf"`/{re.escape(s)}[ `]|`/commit-msg` → `/commit`", t), s


def test_skills_da_tabela_existem():
    for s in FASES:
        existe = (SKILLS / s).is_dir() or (ROOT / "core" / "commands" / f"{s}.md").exists() or s == "commit"
        assert existe, s


def test_ordem_do_fluxo_descrita_uma_vez():
    t = texto() + ciclo()
    assert t.count("entender → plano → fazer → verificar → ship") == 1


def test_comandos_skip_preservados():
    t = ciclo()
    for s in SKIP:
        assert s in t, s


def test_versao_incrementada():
    m = re.search(r"^version:\s*([\d.]+)", texto(), re.M)
    assert m and tuple(map(int, m.group(1).split("."))) >= (3, 0)


def test_referencias_citadas_existem():
    for ref in set(re.findall(r"michi-[a-z-]+\.md", texto() + ciclo())):
        assert (REFS / ref).exists(), ref


def test_sem_regra_duplicada_entre_skill_e_refs():
    """Termos-chave que o SKILL.md só aponta: o texto longo vive numa única reference."""
    t = texto()
    for chave in ["kaizen_hooks.py fire", "Limpar e iniciar o SP", "Se aparecer `[context-guard]", "enganei-me"]:
        assert chave not in t, chave


def test_michi_toma_e_liberta_o_lock_do_sp_ec043():
    ref = (REFS / "michi-orquestracao.md").read_text(encoding="utf-8")
    assert "kf sp-resume <slug> --lock" in ref and "kf sp-resume <slug> --unlock" in ref and "EC-043" in ref


def test_programa_sequencial_por_defeito_e_so_pergunta_em_manual():
    texto = (REFS / "michi-orquestracao.md").read_text(encoding="utf-8")
    assert "sem `execucao:` = sequencial, sem perguntar" in texto
    assert "kf sp-loop start --program <slug>" in texto and "kf sp-handoff --spawn" in texto
    assert "em `modo: manual`, `kf perguntar` «Iniciar o programa?»" in texto
