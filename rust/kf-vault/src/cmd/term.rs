use serde_json::Value;

pub const PREVIEW_LINES: usize = 30;

pub(crate) fn preview(text: &str, max_lines: usize) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    if lines.first().is_some_and(|l| l.trim() == "---") {
        if let Some(end) = lines.iter().skip(1).position(|l| l.trim() == "---") {
            lines = lines[end + 2..].to_vec();
        }
    }
    while lines.first().is_some_and(|l| l.trim().is_empty()) {
        lines.remove(0);
    }
    let mut out: Vec<&str> = lines.iter().take(max_lines).copied().collect();
    if lines.len() > max_lines {
        out.push("…");
    }
    out.join("\n")
}

pub(crate) fn is_yes(answer: &str) -> bool {
    matches!(
        answer.trim().to_lowercase().as_str(),
        "s" | "sim" | "y" | "yes"
    )
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub kind: &'static str,
    pub slug: Option<String>,
    pub queue: String,
    pub target: Option<String>,
    pub reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Protected {
    pub slug: String,
    pub queue: String,
    pub target: Option<String>,
    pub reason: String,
}

fn text(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
        Some(Value::Number(n)) => Some(n.to_string()),
        _ => None,
    }
}

fn classify(
    sp: &Value,
    queue: &str,
    alive: &[String],
    own: Option<&str>,
    dirty: &dyn Fn(Option<&str>) -> Option<bool>,
) -> (Option<Action>, Option<Protected>) {
    let slug = text(sp.get("slug")).unwrap_or_default();
    let state = text(sp.get("estado")).unwrap_or_default();
    let pane = text(sp.get("pane"));
    let live = pane.as_ref().is_some_and(|p| alive.contains(p));
    let protect = |reason: String| {
        (
            None,
            Some(Protected {
                slug: slug.clone(),
                queue: queue.to_string(),
                target: pane.clone(),
                reason,
            }),
        )
    };
    let action = |kind: &'static str, reason: String| {
        (
            Some(Action {
                kind,
                slug: Some(slug.clone()),
                queue: queue.to_string(),
                target: pane.clone(),
                reason,
            }),
            None,
        )
    };
    if state == "ilegível" {
        return protect("estado ilegível".into());
    }
    let active = kf_sp::painel_estado::is_active(&state);
    if active && !live {
        return action(
            "estado-orfao",
            format!("{state} sem painel vivo → bloqueado"),
        );
    }
    if !live {
        return (None, None);
    }
    if pane.as_deref() == own {
        return protect("painel onde corre o comando".into());
    }
    if active {
        return protect(format!("SP {state}"));
    }
    if state != "done" {
        return protect(format!("SP {state} (rever antes de fechar)"));
    }
    let wt = text(sp.get("worktree"));
    match dirty(wt.as_deref()) {
        Some(false) => action("fechar-painel", "SP done, worktree limpa".into()),
        Some(true) => protect("worktree suja".into()),
        None => protect("worktree não verificada".into()),
    }
}

pub fn plan(
    queues: &[Value],
    alive: &[String],
    own: Option<&str>,
    dirty: &dyn Fn(Option<&str>) -> Option<bool>,
) -> (Vec<Action>, Vec<Protected>) {
    let (mut actions, mut protected) = (Vec::new(), Vec::new());
    for q in queues {
        let name = text(q.get("fila")).unwrap_or_default();
        let sps: Vec<Value> = q
            .get("sps")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut held = 0;
        for sp in &sps {
            let (a, p) = classify(sp, &name, alive, own, dirty);
            actions.extend(a);
            if let Some(p) = p {
                protected.push(p);
                held += 1;
            }
        }
        let all_done = sps
            .iter()
            .all(|s| s.get("estado").and_then(Value::as_str) == Some("done"));
        if !sps.is_empty() && held == 0 && all_done {
            actions.push(Action {
                kind: "remover-fila",
                slug: None,
                queue: name,
                target: None,
                reason: "todos os SPs done e sem painéis a proteger".into(),
            });
        }
    }
    (actions, protected)
}

pub fn describe(a: &Action) -> String {
    if a.kind == "remover-fila" {
        return format!("remover-fila   fila {}  ({})", a.queue, a.reason);
    }
    format!(
        "{:<14} {}  painel {}  ({})",
        a.kind,
        a.slug.as_deref().unwrap_or(""),
        a.target.as_deref().unwrap_or("-"),
        a.reason
    )
}

pub fn execute(
    actions: &[Action],
    backend: &dyn kf_orq::pane_backend::Backend,
    root: Option<&std::path::Path>,
) -> (Vec<Action>, Vec<(Action, String)>) {
    let rank = |k: &str| match k {
        "fechar-painel" => 0,
        "estado-orfao" => 1,
        _ => 2,
    };
    let mut ordered: Vec<&Action> = actions.iter().collect();
    ordered.sort_by_key(|a| rank(a.kind));
    let (mut done, mut failed) = (Vec::new(), Vec::new());
    for a in ordered {
        let result: Result<(), String> = match a.kind {
            "fechar-painel" => backend
                .close(a.target.as_deref().unwrap_or(""))
                .map(|_| ())
                .map_err(|e| e.to_string()),
            "estado-orfao" => kf_sp::painel_estado::transition(
                a.slug.as_deref().unwrap_or(""),
                "bloqueado",
                Some("painel morto (kaizen term limpar)"),
                Some(&a.queue),
                root,
                None,
                false,
                &Vec::new(),
            )
            .map(|_| ())
            .map_err(|e| e.to_string()),
            _ => kf_sp::painel_estado::remove_queue(&a.queue, root)
                .map(|_| ())
                .map_err(|e| e.to_string()),
        };
        match result {
            Ok(()) => done.push(a.clone()),
            Err(e) => failed.push((a.clone(), e)),
        }
    }
    (done, failed)
}

pub fn dirty(worktree: Option<&str>) -> Option<bool> {
    let wt = worktree?;
    if !std::path::Path::new(wt).is_dir() {
        return Some(false);
    }
    let out = std::process::Command::new("git")
        .args(["-C", wt, "status", "--porcelain"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    Some(!out.stdout.iter().all(u8::is_ascii_whitespace))
}

pub fn confirm(question: &str, input: &mut dyn FnMut(&str) -> String) -> bool {
    is_yes(&input(&format!("{question} [s/N] ")))
}

pub fn choose(
    options: &[(String, String)],
    input: &mut dyn FnMut(&str) -> String,
    out: &mut dyn std::io::Write,
) -> Option<(String, String)> {
    if options.is_empty() {
        return None;
    }
    for (i, (label, _)) in options.iter().enumerate() {
        let _ = writeln!(out, "{}) {label}", i + 1);
    }
    loop {
        let answer = input("número (q cancela): ").trim().to_lowercase();
        if answer.is_empty() || answer == "q" {
            return None;
        }
        match answer.parse::<usize>() {
            Ok(n) if (1..=options.len()).contains(&n) => {
                let (label, path) = options[n - 1].clone();
                let body = std::fs::read_to_string(&path).unwrap_or_default();
                let _ = write!(
                    out,
                    "\n--- {label} ---\n{}\n---\n",
                    preview(&body, PREVIEW_LINES)
                );
                return Some((label, path));
            }
            _ => {
                let _ = writeln!(out, "inválido: {answer}");
            }
        }
    }
}

fn pane_id(v: Option<&Value>) -> Option<String> {
    text(v)
}

pub fn candidates(
    root_sp: &std::path::Path,
    queues: &[Value],
    alive: &[String],
) -> Vec<kf_sp::sp_list::Sp> {
    let mut panes = std::collections::HashMap::new();
    for q in queues {
        for sp in q.get("sps").and_then(Value::as_array).into_iter().flatten() {
            if let Some(slug) = text(sp.get("slug")) {
                panes.insert(slug, pane_id(sp.get("pane")));
            }
        }
    }
    let mut warnings = String::new();
    kf_sp::sp_list::collect(root_sp, false, &mut warnings)
        .into_iter()
        .filter(|s| s.status == "Doing" && s.kind != "program")
        .filter(|s| {
            !panes
                .get(&s.slug)
                .cloned()
                .flatten()
                .is_some_and(|p| alive.contains(&p))
        })
        .collect()
}

pub fn handoffs(slug: &str, dir: &std::path::Path) -> Vec<String> {
    let suffix = format!("-{slug}.md");
    let mut found: Vec<String> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_file() && e.file_name().to_string_lossy().ends_with(&suffix))
        .map(|e| e.path().to_string_lossy().into_owned())
        .collect();
    found.sort();
    found
}

#[derive(Default, Debug, PartialEq)]
pub struct Args {
    pub mode: String,
    pub apply: bool,
    pub yes: bool,
    pub slug: Option<String>,
}

pub fn parse(args: &[String]) -> Result<Args, String> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(x) = it.next() {
        match x.as_str() {
            "--apply" => a.apply = true,
            "--sim" => a.yes = true,
            "--slug" => a.slug = Some(it.next().ok_or("--slug precisa de valor")?.clone()),
            m @ ("michi" | "limpar" | "retomar") if a.mode.is_empty() => a.mode = m.to_string(),
            other => return Err(format!("argumento inválido: {other}")),
        }
    }
    if a.mode.is_empty() {
        return Err("modo em falta: michi|limpar|retomar".into());
    }
    if (a.mode == "retomar" && a.apply) || (a.mode == "limpar" && a.slug.is_some()) {
        return Err("--apply é só de limpar; --slug é só de retomar".into());
    }
    Ok(a)
}

fn launch(slug: &str, backend: &dyn kf_orq::pane_backend::Backend) -> Result<String, String> {
    let mut ports = super::handoff_spawn::RealPorts::new(&crate::root::vault_root());
    let r = super::michi_handoff_auto::go(&mut ports, slug, None, backend.name(), false);
    if r.ok {
        Ok(r.pane.unwrap_or_default())
    } else {
        Err(r.error.unwrap_or_default())
    }
}

pub fn run(args: &[String]) -> u8 {
    let a = match parse(args) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("erro: {e}");
            return 2;
        }
    };
    let root = crate::root::vault_root();
    let sp_root = super::handoff::default_dir()
        .parent()
        .map(std::path::Path::to_path_buf)
        .unwrap_or_else(|| root.clone());
    let mut input = |q: &str| {
        use std::io::Write;
        print!("{q}");
        let _ = std::io::stdout().flush();
        let mut line = String::new();
        let _ = std::io::stdin().read_line(&mut line);
        line
    };
    let mut out = std::io::stdout();
    let (backend, warn) = kf_orq::term_ls::pick_backend(&root);
    if a.mode == "michi" {
        return run_michi(&a, &sp_root, backend.as_deref(), warn, &mut input, &mut out);
    }
    let Some(backend) = backend.as_deref() else {
        eprintln!(
            "aviso: {}; sem painéis para gerir",
            warn.unwrap_or_else(|| "sem backend de painéis".into())
        );
        return 0;
    };
    let (alive, err) = kf_orq::term_ls::alive_ids(Some(backend));
    let Some(alive) = alive else {
        eprintln!(
            "aviso: {}; não sei que painéis vivem",
            err.unwrap_or_default()
        );
        return 0;
    };
    let queues = kf_sp::painel_estado::queues(None);
    if a.mode == "limpar" {
        return run_limpar(&a, &queues, &alive, backend, &mut input, &mut out);
    }
    run_retomar(&a, &sp_root, &queues, &alive, backend, &mut input, &mut out)
}

fn run_limpar(
    a: &Args,
    queues: &[Value],
    alive: &[String],
    backend: &dyn kf_orq::pane_backend::Backend,
    input: &mut dyn FnMut(&str) -> String,
    out: &mut dyn std::io::Write,
) -> u8 {
    let own = kf_orq::pane_backend::current_pane(&|k| std::env::var(k).ok()).map(|x| x.1);
    let (actions, protected) = plan(queues, alive, own.as_deref(), &dirty);
    for p in &protected {
        let _ = writeln!(
            out,
            "protegido      {}  painel {}  ({})",
            p.slug,
            p.target.as_deref().unwrap_or("-"),
            p.reason
        );
    }
    if actions.is_empty() {
        let _ = writeln!(out, "nada a limpar");
        return 0;
    }
    for x in &actions {
        let _ = writeln!(out, "{}", describe(x));
    }
    if !a.apply {
        let _ = writeln!(
            out,
            "dry-run: {} ação(ões); use --apply para executar",
            actions.len()
        );
        return 0;
    }
    if !a.yes
        && !confirm(
            &format!("executar as {} ações acima?", actions.len()),
            input,
        )
    {
        let _ = writeln!(out, "cancelado");
        return 0;
    }
    let (done, failed) = execute(&actions, backend, None);
    let _ = writeln!(out, "feito: {} ação(ões)", done.len());
    for (x, e) in &failed {
        eprintln!("erro: {}: {e}", describe(x));
    }
    u8::from(!failed.is_empty())
}

fn run_retomar(
    a: &Args,
    sp_root: &std::path::Path,
    queues: &[Value],
    alive: &[String],
    backend: &dyn kf_orq::pane_backend::Backend,
    input: &mut dyn FnMut(&str) -> String,
    out: &mut dyn std::io::Write,
) -> u8 {
    let mut cands = candidates(sp_root, queues, alive);
    if let Some(slug) = &a.slug {
        cands.retain(|s| &s.slug == slug);
        if cands.is_empty() {
            eprintln!("erro: {slug} não está em Doing sem painel vivo");
            return 2;
        }
    }
    if cands.is_empty() {
        let _ = writeln!(out, "nada a retomar");
        return 0;
    }
    let dir = sp_root.join("handoffs");
    for (i, s) in cands.iter().enumerate() {
        let hs = handoffs(&s.slug, &dir);
        match hs.last() {
            Some(h) => {
                let _ = writeln!(out, "{}) {}  handoff: {h}", i + 1, s.slug);
            }
            None => {
                let _ = writeln!(out, "{}) {}  (sem handoff pendente)", i + 1, s.slug);
            }
        }
    }
    let target = if cands.len() > 1 && a.slug.is_none() {
        let r = input("número (q cancela): ").trim().to_lowercase();
        match r.parse::<usize>() {
            Ok(n) if (1..=cands.len()).contains(&n) => cands.remove(n - 1),
            _ => {
                let _ = writeln!(out, "cancelado");
                return 0;
            }
        }
    } else {
        cands.remove(0)
    };
    if !a.yes
        && !confirm(
            &format!("reabrir o michi de {} num painel novo?", target.slug),
            input,
        )
    {
        let _ = writeln!(out, "cancelado");
        return 0;
    }
    match launch(&target.slug, backend) {
        Ok(pane) => {
            if let Err(e) = backend.title(&pane, &target.slug) {
                eprintln!("aviso: painel {pane} sem título ({e})");
            }
            let _ = writeln!(out, "reaberto {} no painel {pane}", target.slug);
            0
        }
        Err(e) => {
            eprintln!("erro a reabrir {}: {e}", target.slug);
            1
        }
    }
}

fn run_michi(
    a: &Args,
    sp_root: &std::path::Path,
    backend: Option<&dyn kf_orq::pane_backend::Backend>,
    warn: Option<String>,
    input: &mut dyn FnMut(&str) -> String,
    out: &mut dyn std::io::Write,
) -> u8 {
    let mut warnings = String::new();
    let all = kf_sp::sp_list::collect(sp_root, true, &mut warnings);
    let options: Vec<(String, String)> = kf_sp::sp_list::eligibility(&all)
        .0
        .into_iter()
        .map(|i| {
            (
                all[i].slug.clone(),
                all[i].path.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let target = if let Some(slug) = &a.slug {
        let Some((_, path)) = options.iter().find(|(s, _)| s == slug) else {
            eprintln!("erro: {slug} não elegível (precisa de TODO/Doing, não ser mãe e ter dependências em Done)");
            return 2;
        };
        let body = std::fs::read_to_string(path).unwrap_or_default();
        let _ = write!(
            out,
            "--- {slug} ---\n{}\n---\n",
            preview(&body, PREVIEW_LINES)
        );
        slug.clone()
    } else if options.is_empty() {
        let _ = writeln!(out, "sem SPs elegíveis");
        return 0;
    } else {
        match choose(&options, input, out) {
            Some((slug, _)) => slug,
            None => {
                let _ = writeln!(out, "cancelado");
                return 0;
            }
        }
    };
    if !a.yes
        && !confirm(
            &format!("lançar o michi de {target} num painel novo?"),
            input,
        )
    {
        let _ = writeln!(out, "cancelado");
        return 0;
    }
    let Some(backend) = backend else {
        if let Some(w) = warn {
            eprintln!("aviso: {w}");
        }
        let _ = writeln!(out, "claude  # depois: /michi {target}");
        return 0;
    };
    match launch(&target, backend) {
        Ok(pane) => {
            if let Err(e) = backend.title(&pane, &target) {
                eprintln!("aviso: painel {pane} sem título ({e})");
            }
            let _ = writeln!(out, "lançado o michi de {target} no painel {pane}");
            0
        }
        Err(e) => {
            eprintln!("erro a lançar o michi de {target}: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn clean(_: Option<&str>) -> Option<bool> {
        Some(false)
    }

    fn queue(sps: Value) -> Vec<Value> {
        vec![json!({"fila": "q1", "sps": sps})]
    }

    fn alive(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn preview_strips_frontmatter_and_truncates() {
        let t = "---\na: 1\n---\n\nl1\nl2\nl3\n";
        assert_eq!(preview(t, 2), "l1\nl2\n…");
        assert_eq!(preview(t, 5), "l1\nl2\nl3");
    }

    #[test]
    fn yes_answers() {
        assert!(is_yes(" Sim "));
        assert!(is_yes("y"));
        assert!(!is_yes(""));
        assert!(!is_yes("n"));
    }

    #[test]
    fn done_with_live_clean_pane_is_closed_then_queue_removed_when_no_live_pane() {
        let q = queue(json!([{"slug": "a", "estado": "done", "pane": "1", "worktree": "/w"}]));
        let (acts, prot) = plan(&q, &alive(&["1"]), None, &clean);
        assert!(prot.is_empty());
        assert_eq!(acts.len(), 2);
        assert_eq!(acts[0].kind, "fechar-painel");
        assert_eq!(acts[1].kind, "remover-fila");
    }

    #[test]
    fn dead_active_sp_becomes_orphan_state() {
        let q = queue(json!([{"slug": "a", "estado": "a-correr", "pane": "9"}]));
        let (acts, _) = plan(&q, &alive(&["1"]), None, &clean);
        assert_eq!(acts.len(), 1);
        assert_eq!(acts[0].kind, "estado-orfao");
        assert!(describe(&acts[0]).starts_with("estado-orfao"));
    }

    #[test]
    fn own_active_dirty_and_unreadable_are_protected() {
        let q = queue(json!([
            {"slug": "own", "estado": "done", "pane": "1"},
            {"slug": "act", "estado": "a-correr", "pane": "2"},
            {"slug": "dirty", "estado": "done", "pane": "3", "worktree": "/w"},
            {"slug": "bad", "estado": "ilegível", "pane": "4"},
            {"slug": "fail", "estado": "falhou", "pane": "5"}
        ]));
        let dirty = |_: Option<&str>| Some(true);
        let (acts, prot) = plan(&q, &alive(&["1", "2", "3", "4", "5"]), Some("1"), &dirty);
        assert!(acts.is_empty());
        let reasons: Vec<&str> = prot.iter().map(|p| p.reason.as_str()).collect();
        assert_eq!(reasons[0], "painel onde corre o comando");
        assert_eq!(reasons[1], "SP a-correr");
        assert_eq!(reasons[2], "worktree suja");
        assert_eq!(reasons[3], "estado ilegível");
        assert!(reasons[4].starts_with("SP falhou"));
    }

    #[test]
    fn unverifiable_worktree_is_protected() {
        let q = queue(json!([{"slug": "a", "estado": "done", "pane": "1", "worktree": "/w"}]));
        let unknown = |_: Option<&str>| None;
        let (acts, prot) = plan(&q, &alive(&["1"]), None, &unknown);
        assert!(acts.is_empty());
        assert_eq!(prot[0].reason, "worktree não verificada");
    }

    struct Fake {
        closed: std::cell::RefCell<Vec<String>>,
    }

    impl kf_orq::pane_backend::Backend for Fake {
        fn name(&self) -> &'static str {
            "fake"
        }
        fn open(
            &self,
            _: &[String],
            _: &str,
            _: Option<&str>,
        ) -> kf_orq::pane_backend::Result<String> {
            Ok(String::new())
        }
        fn list(
            &self,
        ) -> kf_orq::pane_backend::Result<std::collections::BTreeMap<String, Option<String>>>
        {
            Ok(Default::default())
        }
        fn close(&self, id: &str) -> kf_orq::pane_backend::Result<bool> {
            self.closed.borrow_mut().push(id.to_string());
            Ok(true)
        }
        fn screen(&self, _: &str) -> String {
            String::new()
        }
    }

    #[test]
    fn execute_closes_panes_first_and_reports_failures() {
        let fake = Fake {
            closed: Default::default(),
        };
        let acts = vec![
            Action {
                kind: "remover-fila",
                slug: None,
                queue: "".into(),
                target: None,
                reason: String::new(),
            },
            Action {
                kind: "fechar-painel",
                slug: Some("a".into()),
                queue: "q".into(),
                target: Some("7".into()),
                reason: String::new(),
            },
        ];
        let (done, failed) = execute(&acts, &fake, None);
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].kind, "fechar-painel");
        assert_eq!(fake.closed.borrow().as_slice(), ["7"]);
        assert_eq!(failed.len(), 1);
        assert_eq!(failed[0].0.kind, "remover-fila");
    }

    #[test]
    fn dirty_missing_dir_is_clean_and_none_is_unknown() {
        assert_eq!(dirty(Some("/nonexistent-kf-wt")), Some(false));
        assert_eq!(dirty(None), None);
    }

    fn feed(answers: &[&str]) -> impl FnMut(&str) -> String {
        let mut it: std::collections::VecDeque<String> =
            answers.iter().map(|s| s.to_string()).collect();
        move |_| it.pop_front().unwrap_or_default()
    }

    #[test]
    fn parse_validates_modes_and_flags() {
        let v = |a: &[&str]| parse(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert!(v(&["limpar", "--apply"]).unwrap().apply);
        assert_eq!(
            v(&["retomar", "--slug", "x"]).unwrap().slug.as_deref(),
            Some("x")
        );
        assert!(v(&["retomar", "--apply"]).is_err());
        assert!(v(&["limpar", "--slug", "x"]).is_err());
        assert!(v(&[]).is_err());
    }

    #[test]
    fn confirm_needs_explicit_yes() {
        assert!(confirm("q", &mut feed(&["sim"])));
        assert!(!confirm("q", &mut feed(&[""])));
    }

    #[test]
    fn choose_retries_invalid_and_cancels() {
        let dir = std::env::temp_dir().join(format!("kf-term-choose-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("a.md");
        std::fs::write(&f, "---\nx: 1\n---\nbody\n").unwrap();
        let opts = vec![("a".to_string(), f.to_string_lossy().into_owned())];
        let mut out = Vec::new();
        let got = choose(&opts, &mut feed(&["9", "1"]), &mut out);
        assert_eq!(got.unwrap().0, "a");
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("inválido: 9") && text.contains("body"));
        assert!(choose(&opts, &mut feed(&["q"]), &mut Vec::new()).is_none());
        assert!(choose(&[], &mut feed(&[]), &mut Vec::new()).is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn handoffs_match_slug_suffix_sorted() {
        let dir = std::env::temp_dir().join(format!("kf-term-ho-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for n in [
            "2026-12-05-1000-abc.md",
            "2026-12-05-0900-abc.md",
            "2026-12-05-0900-other.md",
        ] {
            std::fs::write(dir.join(n), "x").unwrap();
        }
        let hs = handoffs("abc", &dir);
        assert_eq!(hs.len(), 2);
        assert!(hs[0].contains("0900") && hs[1].contains("1000"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
