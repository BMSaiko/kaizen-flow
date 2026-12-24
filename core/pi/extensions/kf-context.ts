// kaizen-flow para o pi: (1) o /new repõe o último modelo escolhido; (2) ao limiar de handoff pede ao modelo o handoff e a retoma com /new.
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

  // Antes de compactar: escreve um handoff verificável a partir do SP em Doing (kf handoff --precompact).
  pi.on("session_before_compact", async () => {
    try {
      execFileSync(KF, ["handoff", "--precompact"], {
        encoding: "utf-8",
        timeout: 15000,
        stdio: ["ignore", "pipe", "ignore"],
      });
    } catch {
      // o handoff nunca pode estragar a compactação
    }
  });

  // No fim de cada turno: mede o contexto; sem avisos, só o handoff obrigatório em `local_limits.handoff` (tokens) do modelos.json.
  pi.on("turn_end", (_e, ctx) => {
    const tokens = ctx.getContextUsage?.()?.tokens;
    if (!tokens) return;
    const medido = String(Math.round(tokens));
    if (!handoffPedido) {
      if (guard(["--tokens", medido, "--local", "--handoff"], ctx) === "handoff") {
        handoffPedido = true;
        pi.sendUserMessage(
            "[kf-context] Contexto no limiar de handoff: faz já o handoff, sem mais trabalho novo. Se estás a trabalhar num SP (michi, SP em Doing; `kf sp-handoff --resolve` devolve o caminho), corre /sp-handoff (nunca o handoff genérico): " +
              "corre `kf dossier --sp <sp> --fase <fase> --draft` como rascunho e escreve o corpo (uma linha `Rótulo: valor` por campo, sem cabeçalhos: máx. 15 linhas, só o que a sessão nova precisa: Fase, Próximo passo com o comando exato, Jobs em fundo (nenhum, ou pid e log), Ler (máx. 5 ficheiro:linhas), Factos já descobertos, Em aberto; `--write` recusa trabalho fechado e recusa sem `Fase:`, `Próximo passo:` e `Jobs em fundo:`) num ficheiro temporário, `kf sp-handoff --write <sp> --file <corpo>` e `kf sp-handoff --launch <sp> --harness pi`. " +
              "Sem SP: o mesmo corpo com Objetivo em vez de Fase e Jobs, `kf handoff --write --slug <slug> --file <corpo>` e `kf handoff --launch <ficheiro> --agent pi --auto`. Comandos curtos, sem output grande. Depois pára.",
            { deliverAs: "steer" },
          );
        return;
      }
    }
  });
}
