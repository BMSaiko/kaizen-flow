use std::path::Path;

use serde_json::Value;

use kf_orq::pane_backend::Backend;
use kf_sp::panel_state as pe;
use kf_sp::state_base::Fields;

use super::handoff_pane::{send_confirmed, Io, Timing, ENTER_SETTLE, ENTER_TRIES};
use super::handoff_spawn::wait_prompt_io_dead;

pub const QUEUE: &str = "sp-autor";

#[derive(Debug, Clone, PartialEq)]
pub struct Launched {
    pub state: String,
    pub key: String,
    pub pane: Option<String>,
    pub model: String,
    pub msg: Option<String>,
}

pub struct Request<'a> {
    pub slug: &'a str,
    pub label: &'a str,
    pub cmd: &'a [String],
    pub cwd: &'a str,
    pub prompt: &'a str,
    pub root: Option<&'a Path>,
    pub origin: (Option<String>, Option<String>),
}

pub fn key(slug: &str, label: &str) -> String {
    format!("{label}-{slug}")
}

pub fn title(slug: &str, label: &str) -> String {
    format!("{label} {slug}")
}

pub fn queue(root: Option<&Path>) -> Result<String, String> {
    if pe::root(root).join(QUEUE).exists() {
        return Ok(QUEUE.to_string());
    }
    pe::create_queue(Some(QUEUE), "sequencial", None, &[], root, None).map_err(|e| e.msg)
}

pub fn origin_of(
    backend: &dyn Backend,
    env: &dyn Fn(&str) -> Option<String>,
) -> (Option<String>, Option<String>) {
    match kf_orq::pane_backend::current_pane(env) {
        None => (None, None),
        Some((_, pane)) => (backend.titles().get(&pane).cloned(), Some(pane)),
    }
}

pub(crate) fn is_dead(backend: &dyn Backend, pane: &str) -> bool {
    backend.state(pane).is_ok_and(|s| s == "dead")
}

pub fn send_prompt(
    backend: &dyn Backend,
    pane: &str,
    text: &str,
    io: &mut dyn Io,
) -> Result<(), String> {
    let name = backend.name();
    if matches!(name, "tmux" | "herdr") {
        let t = Timing {
            settle: ENTER_SETTLE,
            tries: ENTER_TRIES,
            ..Timing::default()
        };
        let res = wait_prompt_io_dead(io, name, pane, &|| is_dead(backend, pane))
            .and_then(|()| send_confirmed(io, name, pane, text, &t, false).map_err(|e| e.0));
        if res.is_err() && is_dead(backend, pane) {
            return Err(format!(
                "painel {pane} fechou: o agente saiu antes de receber o prompt"
            ));
        }
        return res;
    }
    match backend.send(pane, text) {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("painel {pane}: o envio do prompt falhou")),
        Err(e) => Err(e.to_string()),
    }
}

pub fn release_dead_panes(backend: &dyn Backend, root: Option<&Path>) -> usize {
    let mut freed = 0;
    for q in pe::queues(root) {
        let (Some(fila), Some(sps)) = (
            q.get("fila").and_then(Value::as_str),
            q.get("sps").and_then(Value::as_array),
        ) else {
            continue;
        };
        for sp in sps {
            let active = sp
                .get("estado")
                .and_then(Value::as_str)
                .is_some_and(pe::is_active);
            let dead = sp
                .get("pane")
                .and_then(Value::as_str)
                .is_some_and(|p| is_dead(backend, p));
            if active && dead {
                let slug = sp.get("slug").and_then(Value::as_str).unwrap_or_default();
                if pe::transition(
                    slug,
                    &pe::Change {
                        state: "falhou",
                        msg: Some("painel morto: o painel fechou-se sem fechar o estado"),
                        now: None,
                        force_done: false,
                        fields: &vec![],
                    },
                    Some(fila),
                    root,
                )
                .is_ok()
                {
                    freed += 1;
                }
            }
        }
    }
    freed
}

pub fn launch(req: &Request, backend: &dyn Backend, io: &mut dyn Io) -> Result<Launched, String> {
    let k = key(req.slug, req.label);
    let model = req.cmd.get(2).cloned().unwrap_or_default();
    let res = |state: &str, pane: Option<String>, msg: Option<String>| Launched {
        state: state.to_string(),
        key: k.clone(),
        pane,
        model: model.clone(),
        msg,
    };
    let q = queue(req.root)?;
    let fields: Fields = vec![
        ("modelo".into(), Some(model.clone())),
        ("worktree".into(), Some(req.cwd.to_string())),
        ("origem_titulo".into(), req.origin.0.clone()),
        ("origem_pane".into(), req.origin.1.clone()),
    ];
    let reg = pe::register(&q, &k, req.root, None, &fields).map_err(|e| e.msg)?;
    let reopen: &[&str] = match reg.get("estado").and_then(|v| v.as_str()) {
        Some("done") => &["bloqueado", "pendente"],
        Some("falhou") => &["pendente"],
        _ => &[],
    };
    for state in reopen {
        pe::transition(
            &k,
            &pe::Change {
                state,
                msg: None,
                now: None,
                force_done: false,
                fields: &vec![],
            },
            Some(&q),
            req.root,
        )
        .map_err(|e| e.msg)?;
    }
    let claim: Fields = vec![("modelo".into(), Some(model.clone()))];
    let mut claimed = pe::claim_slot(&k, Some(&q), req.root, None, &claim).map_err(|e| e.msg)?;
    if !claimed && release_dead_panes(backend, req.root) > 0 {
        claimed = pe::claim_slot(&k, Some(&q), req.root, None, &claim).map_err(|e| e.msg)?;
    }
    if !claimed {
        return Ok(res(
            "pendente",
            None,
            Some(format!(
                "sem vaga: {} painéis ativos no total",
                pe::MAX_PARALLEL
            )),
        ));
    }
    let mut pane: Option<String> = None;
    let attempt = (|| -> Result<String, String> {
        let p = backend
            .open(req.cmd, req.cwd, None)
            .map_err(|e| e.to_string())?;
        pane = Some(p.clone());
        let _ = backend.title(&p, &title(req.slug, req.label));
        send_prompt(backend, &p, req.prompt, io)?;
        pe::register(
            &q,
            &k,
            req.root,
            None,
            &vec![("pane".to_string(), Some(p.clone()))],
        )
        .map_err(|e| e.msg)?;
        Ok(p)
    })();
    match attempt {
        Ok(p) => Ok(res("a-correr", Some(p), None)),
        Err(e) => {
            let msg = format!("erro a lançar {k}: {e}");
            let _ = pe::transition(
                &k,
                &pe::Change {
                    state: "falhou",
                    msg: Some(&msg),
                    now: None,
                    force_done: false,
                    fields: &vec![],
                },
                Some(&q),
                req.root,
            );
            if let Some(p) = &pane {
                let _ = backend.close(p);
            }
            Ok(res("falhou", pane, Some(msg)))
        }
    }
}
