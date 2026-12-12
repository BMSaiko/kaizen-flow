"""`kf pr-fechar` (CLI Rust, gh falso no PATH): conflito (EC-019) e gate bloqueante vermelho (UC-032) sem merge."""
import json
import os
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_parity import _kf_bin  # noqa: E402

KF = _kf_bin()
DEV = {"metodo": "worktree-pr", "pr_merge": "auto-se-verde"}
PRONTO = {"state": "OPEN", "mergeable": "MERGEABLE", "statusCheckRollup": [{"status": "COMPLETED", "conclusion": "SUCCESS", "name": "a"}]}
CONFLITO = {"state": "OPEN", "mergeable": "CONFLICTING"}


def _cenario(tmp_path, pr, cfg):
    repo = tmp_path / "repo"
    repo.mkdir()
    (repo / "kaizen.config.json").write_text(json.dumps(cfg), encoding="utf-8")
    bin_ = tmp_path / "bin"
    bin_.mkdir()
    (tmp_path / "resp.json").write_text(json.dumps(pr), encoding="utf-8")
    gh = bin_ / "gh"
    gh.write_text(
        "#!/bin/sh\n"
        f"if [ \"$2\" = merge ]; then echo \"$@\" > '{tmp_path}/merge.txt'; exit 0; fi\n"
        f"cat '{tmp_path}/resp.json'\n",
        encoding="utf-8",
    )
    gh.chmod(0o755)
    return repo, {**os.environ, "PATH": f"{bin_}{os.pathsep}{os.environ['PATH']}"}


def _corre(tmp_path, pr, cfg, extra=()):
    repo, env = _cenario(tmp_path, pr, cfg)
    r = subprocess.run([KF, "pr-fechar", "7", "--repo", str(repo), *extra], capture_output=True, text=True, env=env, timeout=60)
    return r.returncode, r.stdout, (tmp_path / "merge.txt").exists()


@pytest.mark.skipif(not KF, reason="kf binary missing")
def test_conflito_rc12_bloqueia_logo(tmp_path):
    rc, _out, merged = _corre(tmp_path, CONFLITO, {"desenvolvimento": DEV})
    assert rc == 12 and not merged


@pytest.mark.skipif(not KF, reason="kf binary missing")
def test_gate_bloqueante_vermelho_nao_faz_merge_e_bloqueia_sp(tmp_path):
    cfg = {"desenvolvimento": DEV, "qualidade": {"bloqueantes": ["false"], "fases": []}}
    rc, _out, merged = _corre(tmp_path, PRONTO, cfg)
    assert rc == 13 and not merged
