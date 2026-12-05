use serde_json::Value;

pub const PREVIEW_LINES: usize = 30;

pub fn preview(text: &str, max_lines: usize) -> String {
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

pub fn is_yes(answer: &str) -> bool {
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
}
