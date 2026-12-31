use crate::phases::{canonical_of, work_of};
use serde_json::{json, Value};

pub const EC_BEHIND: &str = "EC-020";
pub const EC_CONFLICT: &str = "EC-019";
pub const EC_RED_CI: &str = "EC-059";

#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub ec: Option<String>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub slug: Option<String>,
    pub phase: Option<String>,
    pub cmd: Option<String>,
    pub why: String,
    pub block: Option<Block>,
}

impl Step {
    pub fn nothing(why: &str) -> Step {
        Step {
            slug: None,
            phase: None,
            cmd: None,
            why: why.into(),
            block: None,
        }
    }

    fn blocked(mut self, text: impl Into<String>) -> Step {
        self.block = Some(Block {
            ec: None,
            text: text.into(),
        });
        self
    }

    fn repair(mut self, ec: &str, text: impl Into<String>) -> Step {
        self.block = Some(Block {
            ec: Some(ec.into()),
            text: text.into(),
        });
        self
    }

    pub fn to_json(&self) -> Value {
        json!({
            "sp": self.slug,
            "fase": self.phase,
            "cmd": self.cmd,
            "porque": self.why,
            "bloqueio": self.block.as_ref().map(|b| json!({"ec": b.ec, "texto": b.text})),
        })
    }

    pub fn to_text(&self) -> String {
        let Some(slug) = &self.slug else {
            return format!("{}\n", self.why);
        };
        let phase = self
            .phase
            .as_ref()
            .map(|p| format!(" · {p}"))
            .unwrap_or_default();
        let mut out = format!("{slug}{phase}\n");
        if let Some(b) = &self.block {
            let ec = b.ec.as_ref().map(|e| format!("{e} ")).unwrap_or_default();
            out.push_str(&format!("bloqueio: {ec}{}\n", b.text));
        }
        out.push_str(&format!("porque: {}\n", self.why));
        if let Some(cmd) = &self.cmd {
            out.push_str(&format!("cmd: {cmd}\n"));
        }
        out
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Repair {
    pub ec: String,
    pub what: String,
    pub cmd: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Pr {
    Missing { pushed: bool },
    Open { state: String, detail: String },
    Merged,
    Closed,
    Unknown(String),
    Local,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Audit {
    pub report: String,
    pub done: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Remote {
    pub dir: String,
    pub base: String,
    pub dirty: bool,
    pub behind: bool,
    pub full_gate: bool,
    pub stale: bool,
    pub unpushed: bool,
    pub method: bool,
    pub unreported: bool,
    pub auto_merge: bool,
    pub audit: Option<Audit>,
    pub pr: Pr,
    pub pr_id: String,
    pub pr_repo: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Verdict {
    pub file: String,
    pub result: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Facts {
    pub slug: String,
    pub sp: String,
    pub status: String,
    pub needs_approval: bool,
    pub waiting: Vec<String>,
    pub open: Option<(String, String, bool)>,
    pub missing: Vec<String>,
    pub gated: bool,
    pub gates_declared: bool,
    pub gates_green: bool,
    pub push_allowed: bool,
    pub pr_allowed: bool,
    pub merge_allowed: bool,
    pub plan_gap: Option<String>,
    pub repairs: Vec<Repair>,
    pub remote: Option<Remote>,
    pub verdict: Verdict,
    pub gaps: Vec<String>,
}

pub fn quote(text: &str) -> String {
    let plain = !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_alphanumeric() || "/._-:~+=@".contains(c));
    if plain {
        return text.to_string();
    }
    let mut out = String::from("\"");
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        let escape = match c {
            '"' | '$' | '`' => true,
            '\\' => chars.peek().is_none_or(|n| "\"$`\\".contains(*n)),
            _ => false,
        };
        if escape {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('"');
    out
}

impl Facts {
    fn step(&self, phase: &str, cmd: String, why: impl Into<String>) -> Step {
        Step {
            slug: Some(self.slug.clone()),
            phase: Some(phase.into()),
            cmd: Some(cmd),
            why: why.into(),
            block: None,
        }
    }

    fn journal(&self, action: &str) -> String {
        let root = self
            .remote
            .as_ref()
            .map(|r| format!(" --raiz {}", quote(&r.dir)))
            .unwrap_or_default();
        format!("kf sp-journal {action} --slug {}{root}", self.slug)
    }

    fn begin_or_end(&self, phase: &str, step: &str, work: &str) -> Step {
        match &self.open {
            Some((p, s, _)) if canonical_of(p) == Some(phase) => self.step(
                phase,
                self.journal("fim"),
                format!("{p}/{s} está aberto: {work}, e só depois fechar"),
            ),
            _ => self.step(
                phase,
                self.journal(&format!("passo {phase}/{step}")),
                format!("abrir a fase {phase}: {work}"),
            ),
        }
    }
}

pub fn decide(f: &Facts) -> Step {
    match f.status.as_str() {
        "Done" => {
            let mut s = Step::nothing("SP em Done: nada a fazer");
            s.slug = Some(f.slug.clone());
            s
        }
        "TODO" => start(f),
        _ => doing(f),
    }
}

fn start(f: &Facts) -> Step {
    if f.needs_approval {
        return f
            .step(
                "arranque",
                format!("kf sp-resumo {}", f.slug),
                "o SP ainda não tem o «sim» humano",
            )
            .blocked(format!(
                "mostrar o resumo e, com o «sim», correr `kf sp-aprovar {} --rondas 1`",
                f.slug
            ));
    }
    let step = f.step(
        "arranque",
        format!("kf sp-move {} --start", f.slug),
        "SP aprovado em TODO: passar a Doing",
    );
    if f.waiting.is_empty() {
        step
    } else {
        step.blocked(format!("à espera de: {}", f.waiting.join(", ")))
    }
}

fn doing(f: &Facts) -> Step {
    let phase = f.missing.first().map_or("fecho", String::as_str);
    let merged = f.remote.as_ref().is_some_and(|r| r.pr == Pr::Merged);
    if let Some(r) = f.repairs.first().filter(|_| !merged && phase != "fecho") {
        return f
            .step(
                phase,
                r.cmd.clone(),
                "reparar o repositório antes de continuar",
            )
            .repair(&r.ec, r.what.clone());
    }
    if let Some((p, s, false)) = &f.open {
        return f
            .step(
                canonical_of(p).unwrap_or(phase),
                f.journal(&format!("revertido --fase {p} --passo {s}")),
                format!("{p}/{s} não é idempotente e ficou sem fim"),
            )
            .blocked("desfazer primeiro os efeitos do passo");
    }
    match phase {
        "fecho" => close(f),
        "fechar" => closing(f),
        _ => work(f, phase),
    }
}

fn work(f: &Facts, phase: &str) -> Step {
    let (step, skill) = work_of(phase);
    let s = f.begin_or_end(phase, step, &format!("trabalho da skill `{skill}`"));
    let needs_plan = match phase {
        "preparar" => matches!(&f.open, Some((_, s, _)) if s == "dp"),
        "fazer" => f.open.is_none(),
        _ => false,
    };
    match &f.plan_gap {
        Some(gap) if needs_plan => s.blocked(gap.clone()),
        _ => s,
    }
}

fn closing(f: &Facts) -> Step {
    if !f.gated {
        return gates(f);
    }
    let pending = matches!(&f.open, Some((p, s, _))
        if canonical_of(p) == Some("fechar") && !matches!(s.as_str(), "commit" | "fechar"));
    if !pending {
        return ship(f);
    }
    if f.remote.as_ref().is_some_and(|r| r.stale) {
        return gates(f);
    }
    f.begin_or_end("fechar", "fechar", "fechar o passo que ficou aberto")
}

fn gates(f: &Facts) -> Step {
    if let Some(r) = f.remote.as_ref().filter(|r| r.full_gate) {
        return full_gate(f, r, "fechar");
    }
    if f.gates_declared && !f.gates_green {
        return f.step(
            "fechar",
            format!("kf sp-gates {}", f.slug),
            "gates do SP por provar; vermelho = corrigir e repetir",
        );
    }
    let on_gates =
        matches!(&f.open, Some((p, s, _)) if canonical_of(p) == Some("fechar") && s == "gates");
    let why = if f.gates_declared {
        "gates do SP verdes, por registar no journal"
    } else {
        "o SP não declara gates: verificar à mão e registar"
    };
    if on_gates {
        f.step("fechar", f.journal("fim"), why)
    } else {
        f.step("fechar", f.journal("passo fechar/gates"), why)
    }
}

fn full_gate(f: &Facts, r: &Remote, phase: &str) -> Step {
    if let Some(s) = dirty(f, phase) {
        return s;
    }
    if r.behind {
        return f
            .step(
                phase,
                format!("git -C {} merge {}", quote(&r.dir), quote(&r.base)),
                "o gate completo recusa um ramo atrasado; com conflitos, resolver e commitar",
            )
            .repair(EC_BEHIND, format!("o ramo está atrás de {}", r.base));
    }
    f.step(
        phase,
        format!("kf gate --full --repo {}", quote(&r.dir)),
        "gates do repo por provar neste HEAD; vermelho = corrigir e repetir",
    )
}

fn push(f: &Facts, r: &Remote, why: &str) -> Step {
    if r.stale {
        return full_gate(f, r, "fechar");
    }
    let s = f.step(
        "fechar",
        format!("git -C {} push -u origin HEAD", quote(&r.dir)),
        why,
    );
    allowed(s, f.push_allowed, "push")
}

fn allowed(s: Step, yes: bool, what: &str) -> Step {
    if yes {
        s
    } else {
        s.blocked(format!(
            "o SP não tem `{what}: auto`: pedir autorização humana e gravá-la no SP"
        ))
    }
}

fn dirty(f: &Facts, phase: &str) -> Option<Step> {
    let r = f.remote.as_ref().filter(|r| r.dirty)?;
    Some(
        f.step(
            phase,
            format!("git -C {} status --short", quote(&r.dir)),
            "gates, auditoria e PR só veem o que está commitado",
        )
        .blocked("commitar as alterações da worktree"),
    )
}

fn proofs(f: &Facts, r: &Remote) -> Option<Step> {
    if let Some(a) = r.audit.as_ref().filter(|a| !a.done) {
        return Some(f.step(
            "fechar",
            format!(
                "kf auditar --repo {} --base {} --sp {} --relatorio {}",
                quote(&r.dir),
                quote(&r.base),
                quote(&f.sp),
                quote(&a.report)
            ),
            "o perfil de qualidade pede uma auditoria sem achados; com achados, corrigir e repetir",
        ));
    }
    let verdict = f.verdict.result.as_deref();
    let approved = verdict == Some("APROVADO");
    verdict.filter(|_| !approved).map(|v| {
        f.step(
            "fechar",
            format!("kf next {}", f.slug),
            "veredicto da auditoria por resolver",
        )
        .blocked(format!(
            "veredicto {v} em {}: corrigir os achados e apagar o ficheiro",
            f.verdict.file
        ))
    })
}

struct ShipPlan<'a> {
    remote: &'a Remote,
    dir: String,
    base: &'a str,
    close: String,
    verdict: String,
}

impl<'a> ShipPlan<'a> {
    fn new(f: &Facts, r: &'a Remote) -> Self {
        let dir = quote(&r.dir);
        let base = r.base.strip_prefix("origin/").unwrap_or(&r.base);
        let mut close = format!("kf pr-fechar {} --sp {} --repo {dir}", r.pr_id, f.slug);
        if let Some(a) = &r.audit {
            close.push_str(&format!(" --auditoria-relatorio {}", quote(&a.report)));
        }
        let verdict = match f.verdict.result {
            Some(_) => format!(" --veredicto {}", quote(&f.verdict.file)),
            None => String::new(),
        };
        close.push_str(&verdict);
        Self {
            remote: r,
            dir,
            base,
            close,
            verdict,
        }
    }

    fn watch(&self) -> String {
        format!(
            "kf ci-watch {} --repo {}",
            self.remote.pr_id, self.remote.pr_repo
        )
    }

    fn create(&self, f: &Facts) -> String {
        format!(
            "kf pr-corpo {}{} --repo {} --base {} --criar",
            quote(&f.sp),
            self.verdict,
            self.dir,
            quote(self.base)
        )
    }
}

fn ship_local(f: &Facts, r: &Remote) -> Step {
    if let Some(s) = dirty(f, "fechar") {
        return s;
    }
    if r.stale {
        return full_gate(f, r, "fechar");
    }
    let work = format!("o repo não usa PR: docs e integração do ramo em {}", r.base);
    allowed(
        f.begin_or_end("fechar", "commit", &work),
        f.merge_allowed,
        "merge",
    )
}

fn ship_unrecorded_merge(f: &Facts, r: &Remote) -> Step {
    match &f.open {
        Some((p, _, _)) if canonical_of(p) == Some("fechar") => {
            f.begin_or_end("fechar", "commit", "PR merged, por registar no journal")
        }
        _ => {
            let s = f.step(
                "fechar",
                format!("kf sp-fechar {} --auto-evidencia", f.slug),
                "PR merged: verificar os checks e fechar",
            );
            if r.unreported {
                s.blocked("FALTA: URL do PR em '## Report'")
            } else {
                s
            }
        }
    }
}

fn ship_unpublished(f: &Facts, plan: &ShipPlan, pushed: bool) -> Step {
    if let Some(s) = dirty(f, "fechar") {
        return s;
    }
    if let Some(s) = proofs(f, plan.remote) {
        return s;
    }
    if pushed {
        let s = f.step("fechar", plan.create(f), "ramo publicado e sem PR");
        allowed(s, f.pr_allowed, "pr")
    } else {
        push(f, plan.remote, "docs feitas e commits por publicar")
    }
}

fn ship_green(f: &Facts, plan: &ShipPlan) -> Step {
    if let Some(step) = proofs(f, plan.remote) {
        return step;
    }
    if !plan.remote.method {
        return f
            .step(
                "fechar",
                plan.watch(),
                "PR verde, num repo sem método worktree-pr",
            )
            .blocked("pedir o merge ao humano");
    }
    if !plan.remote.auto_merge {
        return f
            .step(
                "fechar",
                plan.close.clone(),
                "PR verde; depois do merge, registar o ship",
            )
            .blocked("o repo não tem `pr_merge: auto-se-verde`: pedir o merge ao humano");
    }
    allowed(
        f.step("fechar", plan.close.clone(), "PR verde: merge"),
        f.merge_allowed,
        "merge",
    )
}

fn ship_open(f: &Facts, plan: &ShipPlan, state: &str, detail: &str) -> Step {
    match state {
        "erro" => f
            .step(
                "fechar",
                plan.watch(),
                "ver o job e o log; corrigir, commitar e publicar",
            )
            .repair(EC_RED_CI, format!("CI vermelho: {detail}")),
        "conflito" => f
            .step(
                "fechar",
                format!(
                    "git -C {} pull --no-rebase origin {}",
                    plan.dir,
                    quote(plan.base)
                ),
                "trazer a base nova, resolver os conflitos, commitar e publicar",
            )
            .repair(EC_CONFLICT, detail.to_string()),
        "pendente" => f.step("fechar", plan.watch(), "CI a correr"),
        "aguarda-review" => f
            .step("fechar", plan.close.clone(), "PR verde à espera de review")
            .blocked(detail.to_string()),
        _ => ship_green(f, plan),
    }
}

fn ship(f: &Facts) -> Step {
    let Some(r) = &f.remote else {
        return f.begin_or_end("fechar", "commit", "docs e commit do trabalho");
    };
    let plan = ShipPlan::new(f, r);
    match &r.pr {
        Pr::Local => ship_local(f, r),
        Pr::Merged if !r.method => ship_unrecorded_merge(f, r),
        Pr::Merged => f.step("fechar", plan.close, "PR merged, por registar no journal"),
        Pr::Unknown(e) => f
            .step(
                "fechar",
                "gh auth status".into(),
                "estado do PR desconhecido",
            )
            .blocked(e.clone()),
        Pr::Closed => f
            .step("fechar", plan.create(f), "o PR foi fechado sem merge")
            .blocked("confirmar com o humano antes de abrir outro PR"),
        Pr::Missing { pushed } => ship_unpublished(f, &plan, *pushed),
        Pr::Open { .. } if r.dirty || r.unpushed => dirty(f, "fechar")
            .unwrap_or_else(|| push(f, r, "PR aberto com commits locais por publicar")),
        Pr::Open { state, detail } => ship_open(f, &plan, state, detail),
    }
}

fn close(f: &Facts) -> Step {
    let s = f.step(
        "fecho",
        format!("kf sp-fechar {}", f.slug),
        "todas as fases obrigatórias feitas ou saltadas",
    );
    if f.gaps.is_empty() {
        s
    } else {
        s.blocked(f.gaps.join("; "))
    }
}
