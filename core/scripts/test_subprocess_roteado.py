"""Os scripts que lançam processos passam por `painel_backend.run_hidden` / `popen_sem_janela` (ponto único)."""
import importlib.util
import sys
from pathlib import Path
from types import SimpleNamespace


sys.path.insert(0, str(Path(__file__).parent))
import herdr_ops  # noqa: E402
import painel_backend  # noqa: E402


def _carregar(nome):
    spec = importlib.util.spec_from_file_location(nome.replace("-", "_"), Path(__file__).with_name(nome + ".py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def _fake_run(chamadas, stdout="", rc=0):
    def run(*args, **kwargs):
        chamadas.append((args, kwargs))
        return SimpleNamespace(returncode=rc, stdout=stdout, stderr="")
    return run


def test_herdr_ops_run_defeito_usa_run_hidden(monkeypatch):
    chamadas = []
    monkeypatch.setattr(painel_backend, "run_hidden", _fake_run(chamadas, '{"result": {"panes": []}}'))
    assert herdr_ops.HerdrOps().paineis() == []
    assert chamadas[0][0][0][0] == "herdr"


def test_herdr_ops_raiz_repo_usa_run_hidden(monkeypatch, tmp_path):
    chamadas = []
    monkeypatch.setattr(painel_backend, "run_hidden", _fake_run(chamadas, str(tmp_path / ".git") + "\n"))
    assert herdr_ops.HerdrOps.raiz_repo(tmp_path) == str(tmp_path)
    assert chamadas[0][0][0][:3] == ["git", "-C", str(tmp_path)]


def test_spike_herdr_e_servidor_usam_o_ponto_unico(monkeypatch, capsys):
    spike = _carregar("herdr-spike-agent")
    chamadas, pops = [], []
    monkeypatch.setattr(spike, "run_hidden", _fake_run(chamadas, '{"result": {"root_pane": {"pane_id": "p1"}}}'))

    class Srv:
        def wait(self, timeout=None):
            return 0

        def kill(self):
            return None

    monkeypatch.setattr(spike, "popen_sem_janela", lambda argv, modo, **kw: pops.append((argv, modo)) or Srv())
    monkeypatch.setattr(spike.time, "sleep", lambda s: None)
    assert spike.main(["--session", "t"]) in (0, 1)
    assert pops[0][1] == "janela" and pops[0][0][:3] == ["herdr", "--session", "t"]
    assert any(c[0][0][3:5] == ["workspace", "create"] for c in chamadas)
    capsys.readouterr()


def test_ds_verify_arrancar_parar_e_executar_usam_o_ponto_unico(monkeypatch, tmp_path):
    dsv = _carregar("ds-verify")
    chamadas, pops = [], []

    class Proc:
        pid = 4242

        def poll(self):
            return None

        def terminate(self):
            pops.append("terminate")

    monkeypatch.setattr(dsv, "popen_sem_janela", lambda argv, modo, **kw: pops.append((argv, modo, kw.get("shell"))) or Proc())
    monkeypatch.setattr(dsv, "_no_ar", lambda url: len(pops) > 0)
    proc = dsv._arrancar({"url": "http://x", "startCmd": "serve", "startTimeout": 5}, tmp_path)
    assert pops[0] == ("serve", "grupo", True)

    monkeypatch.setattr(dsv, "run_hidden", _fake_run(chamadas))
    monkeypatch.setattr(dsv.os, "name", "nt")
    dsv._parar(proc)
    assert chamadas[0][0][0][:3] == ["taskkill", "/F", "/T"]

    chamadas.clear()
    monkeypatch.setattr(dsv.os, "name", "posix")
    monkeypatch.setattr(dsv.shutil, "which", lambda n: "/usr/bin/node")
    monkeypatch.setattr(dsv, "_arrancar", lambda cfg, repo: None)
    r = dsv.executar_browser({"url": "http://x", "rotas": ["/"]}, tmp_path, tmp_path, {"sm": 640})
    assert chamadas[0][0][0][0] == "/usr/bin/node"
    assert r["semBrowser"] is True
