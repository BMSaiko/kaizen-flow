"""Testes de kf_orcamento: decisão ok|aviso|parar e retoma da fila por orçamento."""
import json
from datetime import datetime

import kaizen_config
import kf_orcamento as orc

AGORA = datetime(2026, 11, 23, 12, 0)
CFG = {"spUsd": 10.0, "diaUsd": 50.0, "falhasSeguidas": 3}


def test_config_sem_chave_e_none(tmp_path):
    assert kaizen_config.orcamento(tmp_path) is None


def test_config_valida_defeitos_e_descarta_invalidos(tmp_path):
    (tmp_path / "kaizen.config.json").write_text(json.dumps({"orcamento": {"diaUsd": 20, "spUsd": -1, "falhasSeguidas": True}}), encoding="utf-8")
    assert kaizen_config.orcamento(tmp_path) == {"spUsd": None, "diaUsd": 20.0, "falhasSeguidas": 3}


def test_ok_abaixo_de_80_por_cento():
    assert orc.decidir(CFG, sp_usd=7.9, dia_usd=39.9, seguidas=2) == {"estado": "ok", "razao": "", "avisos": []}


def test_aviso_a_80_por_cento():
    r = orc.decidir(CFG, sp_usd=8.0, dia_usd=10.0, seguidas=0)
    assert r["estado"] == "aviso" and "spUsd" in r["avisos"][0]


def test_parar_por_dia_sp_e_falhas():
    assert orc.decidir(CFG, dia_usd=50.0)["estado"] == "parar" and "diaUsd" in orc.decidir(CFG, dia_usd=50.0)["razao"]
    assert "spUsd" in orc.decidir(CFG, sp_usd=10.0)["razao"]
    assert "falhasSeguidas" in orc.decidir(CFG, seguidas=3)["razao"]


def test_sem_config_ou_campo_ausente_nunca_para():
    assert orc.decidir(None, sp_usd=999, dia_usd=999, seguidas=99)["estado"] == "ok"
    assert orc.decidir({"spUsd": None, "diaUsd": None, "falhasSeguidas": None}, dia_usd=999)["estado"] == "ok"


# usage/kaizen_usage.py não pode ser lido do repo: a cópia do vault sincroniza só core/
# e não leva usage/. O teste precisa apenas da interface que gasto_dia consome —
# ClaudeTranscripts(root).read(since) e Pricing.load(path).cost(rec) — então a fixture embute um
# double mínimo e autocontido. O comportamento do módulo real já tem cobertura em tests/ (usage).
_USAGE_FIXTURE = """
import glob as _glob
import json as _json
from datetime import datetime as _dt


class ClaudeTranscripts:
    def __init__(self, root=None):
        self.root = root

    def read(self, since=None):
        out = []
        for path in _glob.glob(self.root + "/*/*.jsonl"):
            try:
                lines = open(path, encoding="utf-8", errors="replace")
            except OSError:
                continue
            for line in lines:
                try:
                    d = _json.loads(line)
                    ts = _dt.fromisoformat(d["timestamp"].replace("Z", "+00:00")).astimezone()
                except (ValueError, KeyError, TypeError, AttributeError):
                    continue
                if since and ts < since:
                    continue
                m = d.get("message") or {}
                u = m.get("usage") or {}
                out.append({"ts": ts, "model": m.get("model"),
                            "in": u.get("input_tokens") or 0, "out": u.get("output_tokens") or 0,
                            "cache_read": 0, "cache_write": 0})
        return out


class Pricing:
    def __init__(self, models):
        self.models = models

    @classmethod
    def load(cls, path=None):
        with open(path, encoding="utf-8") as fh:
            data = _json.load(fh)
        return cls(data["models"])

    def cost(self, rec):
        p = self.models.get(rec["model"])
        if p is None:
            return None
        return (rec["in"] * p["in"] + rec["out"] * p["out"]) / 1e6
"""


def test_gasto_dia_sem_kaizen_usage_e_zero(tmp_path):
    assert orc.gasto_dia(AGORA, usage_dir=tmp_path / "inexistente") == 0.0


def test_gasto_dia_soma_so_o_dia_de_hoje(tmp_path):
    usage = tmp_path / "usage"
    usage.mkdir()
    (usage / "kaizen_usage.py").write_text(_USAGE_FIXTURE, encoding="utf-8")
    (usage / "prices.json").write_text(json.dumps({"models": {"m": {"in": 1000000, "out": 0}}}), encoding="utf-8")
    proj = tmp_path / "proj" / "p"
    proj.mkdir(parents=True)
    linha = lambda ts, n: json.dumps({"type": "assistant", "timestamp": ts, "message": {"model": "m", "id": f"i{n}", "usage": {"input_tokens": 1, "output_tokens": 0}}})  # noqa: E731
    (proj / "s1.jsonl").write_text("\n".join([linha("2026-11-23T10:00:00Z", 1), linha("2026-11-22T10:00:00Z", 2)]), encoding="utf-8")
    assert orc.gasto_dia(AGORA, usage_dir=usage, claude_root=str(tmp_path / "proj")) == 1.0
