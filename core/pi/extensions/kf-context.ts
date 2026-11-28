// kaizen-flow para o pi: (1) o /new repõe o último modelo escolhido; (2) avisa perto do limite efetivo do contexto.
// Instalar: `pi -e <kaizen>/core/pi/extensions/kf-context.ts` (ou copiar para ~/.pi/agent/extensions/). Ver docs/pi.md.
// @ts-nocheck
import { execFileSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const GUARD = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "scripts", "context-guard.py");

export default function (pi) {
  let ultimo = "";

  // O módulo é recarregado no /new: o modelo escolhido a meio da sessão vive em process.env.
  pi.on("model_select", (e) => {
    process.env.KF_PI_LAST_MODEL = `${e.model.provider}/${e.model.id}`;
  });

  pi.on("session_start", async (e, ctx) => {
    ultimo = "";
    if (e.reason === "startup" && ctx.model) {
      process.env.KF_PI_LAST_MODEL = `${ctx.model.provider}/${ctx.model.id}`;
    }
    if (e.reason !== "new") return;
    const [provider, ...rest] = (process.env.KF_PI_LAST_MODEL || "").split("/");
    const model = provider ? ctx.modelRegistry.find(provider, rest.join("/")) : undefined;
    if (model) await pi.setModel(model);
  });

  // No fim de cada turno: mede o contexto e avisa uma vez por nível (aviso 85 %, limite 100 %).
  pi.on("turn_end", (_e, ctx) => {
    const tokens = ctx.getContextUsage?.()?.tokens;
    if (!tokens) return;
    let estado = "";
    try {
      estado = execFileSync("python3", ["-I", GUARD, "--tokens", String(Math.round(tokens)), "--local"], {
        encoding: "utf-8",
        timeout: 5000,
        stdio: ["ignore", "pipe", "ignore"], // nada do guard pode sujar o ecrã do pi
      }).trim().split(" ")[1];
    } catch {
      return; // o guard nunca pode estragar uma sessão
    }
    if (estado === "ok" || estado === ultimo) return;
    ultimo = estado;
    ctx.ui.notify(
      `[kf-context] contexto em ${Math.round(tokens / 1000)}k (${estado}): corre /handoff e retoma com handoff.py --launch --agent pi.`,
      estado === "limite" ? "error" : "warning",
    );
  });
}
