"""`kf sp-journal`, `kf sp-preflight` e `kf sp-resume` (CLI Rust): casos de borda do catálogo com processos reais."""
import json
import os
import shutil
import signal
import subprocess
import sys
import threading
from pathlib import Path

import pytest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from test_parity import _kf_bin  # noqa: E402

KF = _kf_bin()
pytestmark = pytest.mark.skipif(not KF, reason="kf binary missing")
SLUG = "sp-cli"
ID = ["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "init.defaultBranch=main"]


def kf(*args, env=None, stdin=subprocess.DEVNULL):
    return subprocess.run([KF, *args], capture_output=True, text=True, encoding="utf-8", env=env, stdin=stdin, timeout=60)


def journal(raiz, slug, evento, fase, passo, *extra):
    r = kf("sp-journal", evento, "--slug", slug, "--fase", fase, "--passo", passo, "--raiz", str(raiz), *extra)
    assert r.returncode == 0, r.stderr


def resume(raiz, *args, env=None):
    return kf("sp-resume", *args, "--raiz", str(raiz), env=env)


def g(repo, *args):
    r = subprocess.run(["git", *ID, "-C", str(repo), *args], capture_output=True, text=True, encoding="utf-8")
    assert r.returncode == 0, r.stderr
    return r.stdout


@pytest.fixture
def repo(tmp_path):
    r = tmp_path / "repo ção"
    r.mkdir()
    g(r, "init", "-q")
    (r / "a.txt").write_text("a\n", encoding="utf-8")
    g(r, "add", "a.txt")
    g(r, "commit", "-q", "-m", "base")
    return r


def wt(repo, slug, branch=None):
    caminho = repo.parent / f"wt-{slug}"
    g(repo, "worktree", "add", "-q", "-b", branch or f"agent/{slug}", str(caminho))
    return caminho


def preflight(repo, *args, env=None):
    return kf("sp-preflight", *args, "--repo", str(repo), env=env)


def test_ec_001_inicio_sem_fim_e_interrompido_e_repete(tmp_path):
    journal(tmp_path, SLUG, "inicio", "dp", "p1")
    journal(tmp_path, SLUG, "fim", "dp", "p1")
    journal(tmp_path, SLUG, "inicio", "da", "p2")
    estado = json.loads(kf("sp-journal", "estado", "--slug", SLUG, "--raiz", str(tmp_path)).stdout)
    assert estado["interrompidos"] == ["p2"] and estado["acao"] == "repetir"
    r = resume(tmp_path, SLUG)
    assert r.returncode == 0 and "em da" in r.stdout and "repetir (idempotente): da/p2" in r.stdout


def test_ec_003_gravacao_atomica_leitor_nunca_ve_json_parcial(tmp_path):
    cp = tmp_path / ".kaizen" / "estado" / f"{SLUG}.json"
    journal(tmp_path, SLUG, "inicio", "da", "0")
    parar = threading.Event()
    parciais = []

    def ler():
        while not parar.is_set():
            try:
                json.loads(cp.read_bytes().decode("utf-8"))
            except FileNotFoundError:
                pass
            except ValueError as e:
                parciais.append(str(e))

    t = threading.Thread(target=ler)
    t.start()
    try:
        for i in range(25):
            journal(tmp_path, SLUG, "fim", "da", str(i))
    finally:
        parar.set()
        t.join()
    assert parciais == []


def test_ec_005_confirmacao_eof_vale_nao_e_nada_muda(repo):
    w = wt(repo, "x")
    (w / "novo.txt").write_text("n", encoding="utf-8")
    r = kf("sp-preflight", "x", "--repo", str(w), "--fix", stdin=subprocess.DEVNULL)
    assert r.returncode == 1 and (w / "novo.txt").exists() and g(w, "stash", "list") == ""


def test_ec_014_pausa_de_rede_recusa_com_o_ec_da_pausa(tmp_path):
    filas = tmp_path / "filas" / "f1"
    filas.mkdir(parents=True)
    (filas / "fila.json").write_text(json.dumps({"programa": "f1", "modo": "sequencial", "ordem": [SLUG]}), encoding="utf-8")
    (filas / f"{SLUG}.json").write_text(
        json.dumps({"estado": "bloqueado", "motivo": "EC-014 rede indisponível: ECONNRESET", "retoma_em": "2099-01-01T00:00:00"}),
        encoding="utf-8")
    journal(tmp_path, SLUG, "inicio", "dp", "p1")
    r = resume(tmp_path, SLUG, env={**os.environ, "SP_FILA_ROOT": str(tmp_path / "filas")})
    assert r.returncode == 1 and r.stderr.startswith("EC-014 O quê: ") and "2099-01-01T00:00:00" in r.stderr


def test_ec_016_fase_gravada_antes_do_handoff(tmp_path):
    journal(tmp_path, SLUG, "inicio", "gates", "g1")
    cp = json.loads((tmp_path / ".kaizen" / "estado" / f"{SLUG}.json").read_text(encoding="utf-8"))
    assert cp["fase"] == "gates" and cp["passo"] == "g1" and cp["interrompido"] is False


def test_ec_021_orfao_e_candidato_a_retoma(tmp_path):
    journal(tmp_path, SLUG, "inicio", "dp", "p1")
    r = resume(tmp_path)
    assert r.returncode == 0 and "retomar sp-cli em dp" in r.stdout


def test_ec_024_checkout_principal_fora_do_ramo_principal(repo):
    g(repo, "checkout", "-q", "-b", "feature")
    r = preflight(repo)
    assert r.returncode == 1 and "EC-024 O quê: " in r.stdout and "checkout main" in r.stdout


def test_ec_029_segundo_dono_e_recusado_com_o_painel(tmp_path):
    assert resume(tmp_path, SLUG, "--lock", "--painel", "painel-7").returncode == 0
    r = resume(tmp_path, SLUG)
    assert r.returncode == 1 and r.stderr.startswith("EC-029 O quê: ") and "painel-7" in r.stderr
    assert resume(tmp_path, SLUG, "--unlock", "--painel", "painel-7").returncode == 0


def test_ec_032_linha_do_meio_invalida_vai_para_quarentena_e_reconstroi(tmp_path):
    journal(tmp_path, SLUG, "inicio", "da", "p1")
    jp = tmp_path / ".kaizen" / "estado" / f"{SLUG}.journal.jsonl"
    jp.write_text("lixo\n" + jp.read_text(encoding="utf-8"), encoding="utf-8")
    r = kf("sp-journal", "estado", "--slug", SLUG, "--raiz", str(tmp_path))
    assert r.returncode == 0 and "quarentena" in r.stderr
    assert json.loads(r.stdout)["corrompido"] is True and not jp.exists()
    assert list(jp.parent.glob("*.corrupt-*"))


def test_ec_036_caminho_longo_da_worktree_erro_claro_sem_criar(repo):
    antes = sorted(p.name for p in repo.parent.iterdir())
    r = preflight(repo, "y", env={**os.environ, "KF_PATH_LIMIT": "10"})
    assert r.returncode == 1 and "EC-036 O quê: " in r.stdout and "core.longpaths" in r.stdout
    assert sorted(p.name for p in repo.parent.iterdir()) == antes


def _interromper(tmp_path, sinal):
    filho = subprocess.Popen(
        [KF, "sp-journal", "hold", "--slug", SLUG, "--raiz", str(tmp_path), "--fase", "da", "--passo", "p1", "--painel", "pf"],
        stdout=subprocess.PIPE, text=True)
    try:
        assert filho.stdout.readline().strip() == "pronto"
        os.kill(filho.pid, sinal)
        rc = filho.wait(10)
    finally:
        filho.kill()
    cp = json.loads((tmp_path / ".kaizen" / "estado" / f"{SLUG}.json").read_text(encoding="utf-8"))
    assert cp["interrompido"] is True and cp["fase"] == "da" and cp["passo"] == "p1"
    assert not (tmp_path / ".kaizen" / "estado" / f"{SLUG}.lock.json").exists()
    return rc


@pytest.mark.skipif(os.name == "nt", reason="sinais POSIX")
def test_ec_038_fecho_da_sessao_grava_checkpoint_e_liberta_o_lock(tmp_path):
    assert _interromper(tmp_path, signal.SIGTERM) == 128 + signal.SIGTERM


@pytest.mark.skipif(os.name == "nt", reason="SIGHUP só em Linux/macOS")
def test_ec_048_sighup_num_processo_real_grava_checkpoint(tmp_path):
    assert _interromper(tmp_path, signal.SIGHUP) == 128 + signal.SIGHUP


def test_ec_040_arvore_suja_lista_ficheiros_sem_alterar(repo):
    w = wt(repo, "x")
    (w / "novo.txt").write_text("n", encoding="utf-8")
    antes = g(w, "status", "--porcelain")
    r = preflight(w, "x")
    assert r.returncode == 1 and "EC-040 O quê: " in r.stdout and "novo.txt" in r.stdout and "stash push -u -m" in r.stdout
    assert g(w, "status", "--porcelain") == antes


def test_ec_041_ramo_errado_propoe_o_checkout(repo):
    w = wt(repo, "x", branch="outro")
    r = preflight(w, "x")
    assert r.returncode == 1 and "EC-041 O quê: " in r.stdout and "outro" in r.stdout and "agent/x" in r.stdout


def test_ec_042_worktree_em_falta_propoe_criar(repo):
    r = preflight(repo, "y")
    assert r.returncode == 1 and "EC-042 O quê: " in r.stdout and "worktree add" in r.stdout and "agent/y" in r.stdout


def test_ec_043_worktree_por_limpar_propoe_prune(repo):
    w = wt(repo, "z")
    shutil.rmtree(w)
    r = preflight(repo)
    assert r.returncode == 1 and "EC-043 O quê: " in r.stdout and "worktree prune" in r.stdout and "--force" not in r.stdout


def test_ec_044_merge_a_meio_so_sugere(repo):
    g(repo, "checkout", "-q", "-b", "lado")
    (repo / "a.txt").write_text("lado\n", encoding="utf-8")
    g(repo, "commit", "-q", "-am", "lado")
    g(repo, "checkout", "-q", "main")
    (repo / "a.txt").write_text("main\n", encoding="utf-8")
    g(repo, "commit", "-q", "-am", "main")
    subprocess.run(["git", *ID, "-C", str(repo), "merge", "lado"], capture_output=True)
    r = preflight(repo)
    assert r.returncode == 1 and "EC-044 O quê: " in r.stdout and "--abort" in r.stdout


def test_ec_045_git_ausente_diz_como_instalar(repo, tmp_path):
    vazio = tmp_path / "vazio"
    vazio.mkdir()
    r = preflight(repo, env={**os.environ, "PATH": str(vazio)})
    assert r.returncode == 1 and "EC-045 O quê: git não está no PATH" in r.stdout and "instalar o git" in r.stdout
