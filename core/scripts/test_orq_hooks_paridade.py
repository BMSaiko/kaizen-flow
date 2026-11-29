"""Paridade `kaizen_hooks.py fire` vs `kf hooks fire`: mesmo rc, stderr, env/stdin vistos pelo hook e linhas de log.

Uso: KF_BIN=$PWD/rust/target/debug/kf python -m pytest core/scripts/test_orq_hooks_paridade.py -q
O lado `kf` salta sem binário (localmente); no CI o binário existe.
"""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import kf_ponte  # noqa: E402

PY = Path(__file__).resolve().parent / "kaizen_hooks.py"
KF = kf_ponte.kf_bin()
PYEXE = sys.executable


def py(code):
    return f'"{PYEXE}" -c "{code}"'


CAPTURA = py("import os,sys;open('out.txt','a').write(os.environ['KAIZEN_EVENT']+'|'+os.environ.get('KAIZEN_SLUG','-')+'|'+sys.stdin.read()+chr(10))")
FALHA = py("import sys;sys.stderr.write('mau');sys.exit(3)")

CASOS = {
    "sem-config": ([], ["sp.created", "--slug", "a"]),
    "captura": ([{"event": "sp.created", "cmd": CAPTURA}], ["sp.created", "--slug", "ábc", "--project", "p"]),
    "condicao-bate": ([{"event": "sp.moved", "cmd": CAPTURA, "if": {"para": "Done"}}], ["sp.moved", "--para", "Done"]),
    "condicao-falha": ([{"event": "sp.moved", "cmd": CAPTURA, "if": {"para": "Done"}}], ["sp.moved", "--para", "Doing"]),
    "evento-outro": ([{"event": "sp.created", "cmd": CAPTURA}], ["sp.moved"]),
    "bloqueante-pre": ([{"event": "sp.moved", "cmd": FALHA, "modo": "bloqueante"}], ["sp.moved", "--phase", "pre"]),
    "bloqueante-post-salta": ([{"event": "sp.moved", "cmd": FALHA, "modo": "bloqueante"}], ["sp.moved", "--phase", "post"]),
    "informativo-aviso": ([{"event": "michi.commit", "cmd": FALHA}], ["michi.commit"]),
    "informativo-pre-salta": ([{"event": "michi.commit", "cmd": FALHA}], ["michi.commit", "--phase", "pre"]),
    "timeout": ([{"event": "sp.moved", "cmd": py("import time;time.sleep(5)"), "timeout": 1, "modo": "bloqueante"}], ["sp.moved"]),
    "inexistente": ([{"event": "sp.moved", "cmd": "kf-nao-existe-xyz"}], ["sp.moved"]),
    "uso-fase": ([], ["sp.moved", "--phase", "x"]),
    "uso-sem-evento": ([], []),
}


def _corre(cmd, tmp, hooks, args):
    repo = tmp / "repo"
    repo.mkdir()
    (repo / "kaizen-hooks.json").write_text(json.dumps({"hooks": hooks}), encoding="utf-8")
    home = tmp / "home"
    home.mkdir()
    env = {**os.environ, "KAIZEN_REPO": str(repo), "HOME": str(home), "USERPROFILE": str(home)}
    r = subprocess.run([*cmd, *args], capture_output=True, text=True, env=env, timeout=30, cwd=repo)
    out = repo / "out.txt"
    log = home / ".claude" / "kaizen-hooks.log"
    log_txt = re.sub(r"^\S+ ", "", log.read_text(), flags=re.M) if log.exists() else ""
    # o bloco `usage:` (quebrado em linhas pelo argparse) não é replicado: compara-se só a linha `error:`
    erro = r.stderr.strip().splitlines()[-1] if "usage:" in r.stderr else r.stderr
    return r.returncode, r.stdout, erro, out.read_text() if out.exists() else "", log_txt


@pytest.mark.skipif(not KF, reason="binário kf ausente")
@pytest.mark.parametrize("nome", sorted(CASOS))
def test_paridade(nome, tmp_path):
    hooks, args = CASOS[nome]
    a, b = tmp_path / "a", tmp_path / "b"
    a.mkdir()
    b.mkdir()
    rp = _corre([PYEXE, "-I", str(PY), "fire"], a, hooks, args)
    rr = _corre([KF, "hooks", "fire"], b, hooks, args)
    assert rr == rp
