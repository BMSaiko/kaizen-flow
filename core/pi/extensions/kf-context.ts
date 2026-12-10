// kaizen-flow para o pi: (1) o /new repõe o último modelo escolhido; (2) avisa perto do limite efetivo do contexto; (3) ao limiar de handoff pede ao modelo o handoff e a retoma com /new.
// Instalar: `pi -e <kaizen>/core/pi/extensions/kf-context.ts` (ou copiar para ~/.pi/agent/extensions/). Ver docs/pi.md.
// @ts-nocheck
import { execFileSync } from "node:child_process";

const KF = process.env.KF_BIN || "kf";

export default function (pi) {
  let ultimo = "";
  let handoffPedido = false;
  let guardFalhou = false;

  // `kf context-guard <args>`: o estado vem no 2.º campo ("<tokens> <estado>"). Uma falha desliga o
  // aviso da sessão e é mostrada uma única vez; o guard nunca pode estragar uma sessão.
  const guard = (args, ctx) => {
    if (guardFalhou) return "";
    try {
      return execFileSync(KF, ["context-guard", ...args], {
        encoding: "utf-8", timeout: 5000, stdio: ["ignore", "pipe", "ignore"], // nada do guard pode sujar o ecrã do pi
      }).trim().split(" ")[1] ?? "";
    } catch {
      guardFalhou = true;
      ctx.ui.notify("[kf-context] kf context-guard falhou: aviso de contexto desligado", "error");
      return "";
    }
  };

  // O módulo é recarregado no /new: o modelo escolhido a meio da sessão vive em process.env.
  pi.on("model_select", (e) => {
    process.env.KF_PI_LAST_MODEL = `${e.model.provider}/${e.model.id}`;
  });

  pi.on("session_start", async (e, ctx) => {
    ultimo = "";
    handoffPedido = false;
    if (e.reason === "startup" && ctx.model) {
      process.env.KF_PI_LAST_MODEL = `${ctx.model.provider}/${ctx.model.id}`;
    }
    if (e.reason !== "new") return;
    const [provider, ...rest] = (process.env.KF_PI_LAST_MODEL || "").split("/");
    const model = provider ? ctx.modelRegistry.find(provider, rest.join("/")) : undefined;
    if (model) await pi.setModel(model);
  });

  // No fim de cada turno: mede o contexto e avisa uma vez por nível. Perfil pi: limite =
  // `pi.contexto_efetivo` do modelos.json, `pi.aviso` e `pi.handoff` (tokens) fixam o aviso e o handoff obrigatório; sem eles, 72,5 % e max(80 %, limite-15K).
  pi.on("turn_end", (_e, ctx) => {
    const tokens = ctx.getContextUsage?.()?.tokens;
    if (!tokens) return;
    const medido = String(Math.round(tokens));
    if (!handoffPedido) {
      if (guard(["--tokens", medido, "--local", "--handoff"], ctx) === "handoff") {
        handoffPedido = true;
        pi.sendUserMessage(
            "[kf-context] Contexto no limiar de handoff: faz já o handoff, sem mais trabalho novo. Se estás a trabalhar num SP (michi, SP em Doing; `kf sp-handoff --resolve` devolve o caminho), corre /sp-handoff (nunca o handoff genérico): " +
              "escreve o corpo (## Estado, ## Último passo, ## Próximo passo, ## Ficheiros tocados, ## Gates por correr, ## Decisões) num ficheiro temporário, `kf sp-handoff --write <sp> --file <corpo>` e `kf sp-handoff --launch <sp> --harness pi`. " +
              "Sem SP: o mesmo corpo, `kf handoff --write --slug <slug> --file <corpo>` e `kf handoff --launch <ficheiro> --agent pi --auto`. Comandos curtos, sem output grande. Depois pára.",
            { deliverAs: "steer" },
          );
        return;
      }
    }
    const estado = guard(["--tokens", medido, "--local"], ctx);
    if (!estado || estado === "ok" || estado === ultimo) return;
    ultimo = estado;
    ctx.ui.notify(
      `[kf-context] contexto em ${Math.round(tokens / 1000)}k (${estado}): com SP em Doing corre /sp-handoff (--harness pi); sem SP, /handoff (--agent pi).`,
      estado === "limite" ? "error" : "warning",
    );
  });
}
