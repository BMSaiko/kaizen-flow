use crate::cli;
use crate::json::{self, Json};
use crate::loop_state as ls;
use crate::loops;
use crate::time;

const SUBCOMMANDS: [&str; 9] = [
    "set",
    "get",
    "clear",
    "adotar",
    "ativos",
    "log",
    "tentativa",
    "lock",
    "unlock",
];

fn fail(msg: &str) -> u8 {
    eprintln!("erro: {msg}");
    1
}

fn without_flags(args: &[String], flags: &[&str]) -> Vec<String> {
    let mut out = vec![];
    let mut skip = false;
    for a in args {
        if skip {
            skip = false;
        } else if flags.contains(&a.as_str()) {
            skip = true;
        } else if !flags.iter().any(|f| a.starts_with(&format!("{f}="))) {
            out.push(a.clone());
        }
    }
    out
}

fn value_or_null(v: Option<String>) -> Json {
    v.map(Json::Str).unwrap_or(Json::Null)
}

fn truthy(v: &Json) -> bool {
    match v {
        Json::Null => false,
        Json::Str(s) => !s.is_empty(),
        Json::Int(n) => *n != 0,
        _ => true,
    }
}

fn run_set(args: &[String]) -> Result<u8, String> {
    let pos = without_flags(
        args,
        &["--fim", "--perm", "--acao", "--alvos", "--acoes", "--tz"],
    );
    let skill = pos
        .first()
        .ok_or("the following arguments are required: skill")?;
    let tz = cli::valor(args, "--tz");
    let now = time::agora();
    let existing = ls::get_state(skill, None, now);
    let end = match (cli::valor(args, "--fim"), &existing) {
        (Some(text), _) => ls::parse_end(&text, now, tz.as_deref())?,
        (None, Some(d)) => d
            .get("fim")
            .and_then(Json::as_i64)
            .ok_or("existing state has no end time: pass --fim")?,
        (None, None) => {
            return Err(format!(
                "no active state for {skill}: --fim is required to create it"
            ))
        }
    };
    let previous = existing.unwrap_or(Json::Obj(vec![]));
    let field = |flag: &str, key: &str| match cli::valor(args, flag) {
        Some(v) => value_or_null(Some(v)),
        None => previous.get(key).cloned().unwrap_or(Json::Null),
    };
    let mut owner: Vec<(&str, Json)> = ls::env_owner()
        .into_iter()
        .map(|(k, v)| {
            let value = if truthy(&v) {
                v
            } else {
                previous.get(k).cloned().unwrap_or(Json::Null)
            };
            (k, value)
        })
        .collect();
    let prev_session = previous.get("sessao").filter(|v| truthy(v));
    if let Some(ps) = prev_session {
        if owner[0].1 != *ps {
            owner = owner
                .iter()
                .map(|(k, _)| (*k, previous.get(k).cloned().unwrap_or(Json::Null)))
                .collect();
        }
    }
    let mut fields: Vec<(&str, Json)> = vec![
        ("perm", field("--perm", "perm")),
        ("acao", field("--acao", "acao")),
        ("alvos", field("--alvos", "alvos")),
        ("acoes", field("--acoes", "acoes")),
    ];
    fields.extend(owner);
    let data = ls::set_state(skill, end, None, &fields)?;
    println!("{}", json::dumps(&data, false));
    Ok(0)
}

fn run_get(skill: &str) -> Result<u8, String> {
    match ls::get_state(skill, None, time::agora()) {
        Some(d) => {
            println!("{}", json::dumps(&d, false));
            Ok(0)
        }
        None => {
            eprintln!("sem estado ativo: {skill}");
            Ok(1)
        }
    }
}

fn run_adopt(skill: &str) -> Result<u8, String> {
    let Some(d) = ls::get_state(skill, None, time::agora()) else {
        eprintln!("sem estado ativo: {skill}");
        return Ok(1);
    };
    let end = d.get("fim").and_then(Json::as_i64).unwrap_or(0);
    let mut fields: Vec<(&str, Json)> = vec![];
    let pairs = match &d {
        Json::Obj(p) => p.clone(),
        _ => vec![],
    };
    let kept: Vec<(String, Json)> = pairs
        .into_iter()
        .filter(|(k, _)| !["skill", "fim", "sessao", "pid"].contains(&k.as_str()))
        .collect();
    for (k, v) in &kept {
        fields.push((k.as_str(), v.clone()));
    }
    fields.extend(ls::env_owner());
    let data = ls::set_state(skill, end, None, &fields)?;
    kf_core::pending_handoff::clear(&crate::loops::base_dir(None), skill);
    println!("{}", json::dumps(&data, false));
    Ok(0)
}

fn dispatch(cmd: &str, args: &[String]) -> Result<u8, String> {
    if cmd == "set" {
        return run_set(args);
    }
    let pos = cli::posicionais(args);
    let need = |n: usize, what: &str| -> Result<(), String> {
        if pos.len() < n {
            Err(format!("the following arguments are required: {what}"))
        } else {
            Ok(())
        }
    };
    match cmd {
        "get" => {
            need(1, "skill")?;
            run_get(&pos[0])
        }
        "adotar" => {
            need(1, "skill")?;
            run_adopt(&pos[0])
        }
        "clear" => {
            need(1, "skill")?;
            ls::clear(&pos[0], None)?;
            Ok(0)
        }
        "log" => {
            need(2, "skill, linha")?;
            ls::log(&pos[0], &pos[1], None, time::agora())?;
            Ok(0)
        }
        "tentativa" => {
            need(2, "skill, chave")?;
            let n = ls::attempt(&pos[0], &pos[1], None)?;
            println!("{n}");
            Ok(if n <= ls::ATTEMPT_CEILING { 0 } else { 1 })
        }
        "lock" => {
            need(2, "skill, repo")?;
            if !ls::lock(&pos[0], &pos[1], None, time::agora())? {
                eprintln!("repo ocupado por outro loop: {}", pos[1]);
                return Ok(1);
            }
            Ok(0)
        }
        "unlock" => {
            need(2, "skill, repo")?;
            ls::unlock(&pos[0], &pos[1], None)?;
            Ok(0)
        }
        _ => {
            for d in ls::active(None, time::agora(), None) {
                println!("{}", json::dumps(&d, false));
            }
            let _ = loops::base_dir(None);
            Ok(0)
        }
    }
}

pub fn run(args: &[String]) -> u8 {
    let Some(cmd) = args.first() else {
        eprintln!("usage: kf loop-state {{{}}} ...", SUBCOMMANDS.join(","));
        return 2;
    };
    if cmd == "--help" || cmd == "-h" {
        println!("usage: kf loop-state {{{}}} ...", SUBCOMMANDS.join(","));
        return 0;
    }
    if !SUBCOMMANDS.contains(&cmd.as_str()) {
        eprintln!(
            "usage: kf loop-state {{{}}} ...\nkf loop-state: error: invalid choice: '{cmd}'",
            SUBCOMMANDS.join(",")
        );
        return 2;
    }
    match dispatch(cmd, &args[1..]) {
        Ok(rc) => rc,
        Err(e) => fail(&e),
    }
}
