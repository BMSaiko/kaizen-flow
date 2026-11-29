"""Paridade `pr_fechar.py` vs `kf pr-fechar` (gh falso no PATH, kaizen.config.json em tmp): mesmo stdout e rc.

Uso: python -m pytest core/scripts/test_orq_pr_fechar_paridade.py -q
rc: pytest. O lado `kf` salta sem binário (localmente); no CI o binário existe.
"""
import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kf_ponte  # noqa: E402

HERE = Path(__file__).resolve().parent
PY = HERE / "pr_fechar.py"
PONTE = HERE / "pr_fechar_ponte.py"
KF = kf_ponte.kf_bin()

PRONTO = {"state": "OPEN", "mergeable": "MERGEABLE", "statusCheckRollup": [{"status": "COMPLETED", "conclusion": "SUCCESS", "name": "a"}]}
ERRO = {"state": "OPEN", "statusCheckRollup": [{"status": "COMPLETED", "conclusion": "FAILURE", "name": "ci", "detailsUrl": "http://x/1"}]}
DEV = {"metodo": "worktree-pr", "pr_merge": "auto-se-verde"}


def _cenario(tmp_path, pr, cfg, merge_rc=0):
    repo = tmp_path / "repo"
    repo.mkdir(exist_ok=True)
    (repo / "kaizen.config.json").write_text(json.dumps(cfg), encoding="utf-8")
    bin_ = tmp_path / "bin"
    bin_.mkdir(exist_ok=True)
    (tmp_path / "resp.json").write_text(json.dumps(pr), encoding="utf-8")
    gh = bin_ / "gh"
    gh.write_text(
        "#!/bin/sh\n"
        f"if [ \"$2\" = merge ]; then echo \"$@\" > '{tmp_path}/merge.txt'; "
        f"[ {merge_rc} -ne 0 ] && echo 'merge recusado' >&2; exit {merge_rc}; fi\n"
        f"cat '{tmp_path}/resp.json'\n",
        encoding="utf-8",
    )
    gh.chmod(0o755)
    return repo, {**os.environ, "PATH": f"{bin_}{os.pathsep}{os.environ['PATH']}", "KF_PR_FECHAR_PONTE": str(PONTE)}


def _corre(cmd, env, args):
    r = subprocess.run([*cmd, *args], capture_output=True, text=True, env=env, timeout=60)
    return r.returncode, r.stdout


def _ambos(tmp_path, pr, cfg, extra=(), merge_rc=0):
    repo, env = _cenario(tmp_path, pr, cfg, merge_rc)
    args = ["7", "--repo", str(repo), *extra]
    py = _corre([sys.executable, "-I", str(PY)], env, args)
    merge_py = (tmp_path / "merge.txt").read_text() if (tmp_path / "merge.txt").exists() else None
    (tmp_path / "merge.txt").unlink(missing_ok=True)
    rs = _corre([KF, "pr-fechar"], env, args)
    merge_rs = (tmp_path / "merge.txt").read_text() if (tmp_path / "merge.txt").exists() else None
    return (py, merge_py), (rs, merge_rs)


def _q(bloq, fases=("auditar", "review")):
    return {"desenvolvimento": DEV, "qualidade": {"bloqueantes": bloq, "fases": list(fases)}}


CASOS = {
    "ja-merged": ({"state": "MERGED"}, {"desenvolvimento": DEV}, ()),
    "closed": ({"state": "CLOSED"}, {"desenvolvimento": DEV}, ()),
    "conflito": ({"state": "OPEN", "mergeable": "CONFLICTING"}, {"desenvolvimento": DEV}, ()),
    "vermelho-corrigivel": (ERRO, {"desenvolvimento": DEV}, ()),
    "vermelho-esgotado": (ERRO, {"desenvolvimento": DEV}, ("--tentativa", "3")),
    "merge-squash": (PRONTO, {"desenvolvimento": DEV}, ()),
    "merge-rebase": (PRONTO, {"desenvolvimento": {**DEV, "merge_estrategia": "rebase"}}, ()),
    "sem-permissao": (PRONTO, {"desenvolvimento": {**DEV, "pr_merge": "nunca"}}, ()),
    "sem-metodo": (PRONTO, {}, ()),
    "metodo-direto": (PRONTO, {"desenvolvimento": {"metodo": "direto"}}, ()),
    "gate-vermelho": (PRONTO, _q(["false"], ["consultivos-nao-existe"]), ()),
    "gate-verde-sem-prova": (PRONTO, _q(["true"]), ()),
    "gate-verde-fases-vazias": (PRONTO, _q(["true"], []), ()),
}


@pytest.mark.skipif(not KF, reason="binário kf ausente")
@pytest.mark.parametrize("nome", sorted(CASOS))
def test_desfechos(nome, tmp_path):
    pr, cfg, extra = CASOS[nome]
    py, rs = _ambos(tmp_path, pr, cfg, extra)
    assert rs == py


@pytest.mark.skipif(not KF, reason="binário kf ausente")
def test_prova_cumprida_faz_merge(tmp_path):
    (tmp_path / "aud.txt").write_text("cabeçalho\nsem achados\n", encoding="utf-8")
    (tmp_path / "rev.json").write_text('{"veredicto": "APROVADO"}', encoding="utf-8")
    extra = ("--auditoria-relatorio", str(tmp_path / "aud.txt"), "--review-estado", str(tmp_path / "rev.json"))
    py, rs = _ambos(tmp_path, PRONTO, _q(["true"]), extra)
    assert rs == py and py[0][0] == 0


@pytest.mark.skipif(not KF, reason="binário kf ausente")
def test_merge_recusado(tmp_path):
    py, rs = _ambos(tmp_path, PRONTO, {"desenvolvimento": DEV}, merge_rc=1)
    assert rs == py and py[0][0] == 11


@pytest.mark.skipif(not KF, reason="binário kf ausente")
def test_uso(tmp_path):
    repo, env = _cenario(tmp_path, PRONTO, {"desenvolvimento": DEV})
    for args in (["--admin"], ["abc"], [], ["7", "--tentativa", "x"], ["7", "8"]):
        py = subprocess.run([sys.executable, "-I", str(PY), *args], capture_output=True, text=True, env=env).returncode
        rs = subprocess.run([KF, "pr-fechar", *args], capture_output=True, text=True, env=env).returncode
        assert rs == py, args
