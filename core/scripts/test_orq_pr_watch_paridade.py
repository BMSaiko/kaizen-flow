"""Paridade `pr_watch.py` vs `kf pr-watch` (--uma-vez, gh falso no PATH): mesmo stdout e mesmo rc.

Uso: python -m pytest core/scripts/test_orq_pr_watch_paridade.py -q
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

PY = Path(__file__).resolve().parent / "pr_watch.py"
KF = kf_ponte.kf_bin()


def chk(**kw):
    return kw


CASOS = {
    "merged": {"state": "MERGED"},
    "closed": {"state": "CLOSED"},
    "pronto": {"state": "OPEN", "mergeable": "MERGEABLE", "statusCheckRollup": [chk(status="COMPLETED", conclusion="SUCCESS", name="a")]},
    "erro": {"state": "OPEN", "mergeable": "MERGEABLE", "statusCheckRollup": [chk(status="COMPLETED", conclusion="FAILURE", name="ci", detailsUrl="http://x/1"), chk(status="COMPLETED", conclusion="TIMED_OUT", name="b")]},
    "erro-contexto": {"state": "OPEN", "statusCheckRollup": [{"__typename": "StatusContext", "context": "ctx", "state": "ERROR", "targetUrl": "http://t"}]},
    "erro-sem-url": {"state": "OPEN", "statusCheckRollup": [{"status": "COMPLETED", "conclusion": "CANCELLED"}]},
    "conflito": {"state": "OPEN", "mergeable": "CONFLICTING"},
    "pendente-check": {"state": "OPEN", "mergeable": "MERGEABLE", "statusCheckRollup": [chk(status="IN_PROGRESS")]},
    "pendente-unknown": {"state": "OPEN", "mergeable": "UNKNOWN"},
    "review": {"state": "OPEN", "mergeable": "MERGEABLE", "reviewDecision": "REVIEW_REQUIRED"},
    "changes": {"state": "OPEN", "mergeable": "MERGEABLE", "reviewDecision": "CHANGES_REQUESTED"},
    "neutro": {"state": "OPEN", "mergeable": "MERGEABLE", "statusCheckRollup": [chk(status="COMPLETED", conclusion="NEUTRAL"), chk(status="COMPLETED", conclusion="SKIPPED")]},
    "nulos": {"state": "OPEN", "mergeable": None, "statusCheckRollup": None, "reviewDecision": None},
}


def _gh(tmp_path, corpo, rc=0, err=""):
    bin_ = tmp_path / "bin"
    bin_.mkdir(exist_ok=True)
    (tmp_path / "resp.json").write_text(corpo, encoding="utf-8")
    gh = bin_ / "gh"
    gh.write_text(f"#!/bin/sh\n[ {rc} -ne 0 ] && {{ echo '{err}' >&2; exit {rc}; }}\ncat '{tmp_path}/resp.json'\n", encoding="utf-8")
    gh.chmod(0o755)
    return {**os.environ, "PATH": f"{bin_}{os.pathsep}{os.environ['PATH']}"}


def _corre(cmd, env, args):
    r = subprocess.run([*cmd, *args], capture_output=True, text=True, env=env, timeout=30)
    return r.returncode, r.stdout


def _ambos(tmp_path, corpo, args, **gh):
    env = _gh(tmp_path, corpo, **gh)
    return _corre([sys.executable, "-I", str(PY)], env, args), _corre([KF, "pr-watch"], env, args)


@pytest.mark.skipif(not KF, reason="binário kf ausente")
@pytest.mark.parametrize("nome", sorted(CASOS))
def test_estados(nome, tmp_path):
    py, rs = _ambos(tmp_path, json.dumps(CASOS[nome]), ["7", "--uma-vez"])
    assert rs == py


@pytest.mark.skipif(not KF, reason="binário kf ausente")
def test_json_invalido_e_gh_falha_param_com_rc4(tmp_path):
    # sem --uma-vez: 5 falhas seguidas com intervalo mínimo de 10 s seria lento; só o ramo de PR inválido e de uso
    for args in (["--admin"], ["abc"], ["https://x/y"], []):
        env = _gh(tmp_path, "{}")
        py = subprocess.run([sys.executable, "-I", str(PY), *args], capture_output=True, text=True, env=env).returncode
        rs = subprocess.run([KF, "pr-watch", *args], capture_output=True, text=True, env=env).returncode
        assert rs == py, args


@pytest.mark.skipif(not KF, reason="binário kf ausente")
def test_url_aceite(tmp_path):
    py, rs = _ambos(tmp_path, json.dumps(CASOS["merged"]), ["https://github.com/a/b/pull/3", "--uma-vez"])
    assert rs == py and py[1] == "PR https://github.com/a/b/pull/3: merged\n"
