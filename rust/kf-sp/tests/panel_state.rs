#![cfg(test)]
use jiff::civil::date;
use kf_sp::panel_state::{
    active_queues, claim_slot, create_queue, find_queue, free_slots, queues, read_queue,
    read_sp_of, register, remove_queue, transition, Change, MAX_PARALLEL,
};
use kf_sp::state_migration::migrate_old;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn tmp(name: &str) -> PathBuf {
    let d = kf_test::scratch(&format!("kf-painel-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn t0() -> Option<jiff::civil::DateTime> {
    Some(date(2026, 11, 11).at(10, 0, 0, 0))
}

fn order(prefix: &str, n: usize) -> Vec<String> {
    (0..n).map(|i| format!("{prefix}{i}")).collect()
}

fn two_queues(root: &Path, n: usize) -> (String, String) {
    let a = create_queue(
        Some("prog-a"),
        "sequencial",
        None,
        &order("a", n),
        Some(root),
        t0(),
    )
    .unwrap();
    let b = create_queue(
        Some("prog-b"),
        "sequencial",
        None,
        &order("b", n),
        Some(root),
        t0(),
    )
    .unwrap();
    (a, b)
}

fn tr(root: &Path, slug: &str, state: &str) -> Result<(), String> {
    transition(
        slug,
        &Change {
            state,
            msg: None,
            now: t0(),
            force_done: false,
            fields: &vec![],
        },
        None,
        Some(root),
    )
    .map(|_| ())
    .map_err(|e| e.msg)
}

fn snapshot(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    fn walk(base: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.insert(
                    p.strip_prefix(base).unwrap().to_string_lossy().into_owned(),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
    }
    walk(root, root, &mut out);
    out
}

fn state_of(root: &Path, q: &str, slug: &str) -> String {
    read_sp_of(q, slug, Some(root)).unwrap()["estado"]
        .as_str()
        .unwrap()
        .to_string()
}

#[test]
fn create_queue_writes_queue_and_one_json_per_sp() {
    let root = tmp("create");
    let limits = json!({"max": 5}).as_object().cloned();
    let fid = create_queue(
        Some("prog-a"),
        "sequencial",
        limits,
        &order("x", 2),
        Some(&root),
        t0(),
    )
    .unwrap();
    let queue: Value =
        serde_json::from_slice(&std::fs::read(root.join(&fid).join("fila.json")).unwrap()).unwrap();
    assert_eq!(queue["programa"], "prog-a");
    assert_eq!(queue["modo"], "sequencial");
    assert_eq!(queue["limites"], json!({"max": 5}));
    assert_eq!(queue["ordem"], json!(["x0", "x1"]));
    let sp = read_sp_of(&fid, "x0", Some(&root)).unwrap();
    assert_eq!(sp["estado"], "pendente");
    for key in [
        "estado", "modelo", "worktree", "pane", "inicio", "fim", "msg",
    ] {
        assert!(sp.contains_key(key), "{key}");
    }
    let leftovers: Vec<String> = snapshot(&root)
        .into_keys()
        .filter(|k| k.ends_with(".tmp") || k.ends_with(".lock"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn queues_are_isolated() {
    let root = tmp("isolated");
    let (a, b) = two_queues(&root, 3);
    register(
        &a,
        "a0",
        Some(&root),
        t0(),
        &vec![
            ("modelo".into(), Some("claude-opus-5-5".into())),
            ("pane".into(), Some("7".into())),
        ],
    )
    .unwrap();
    tr(&root, "a0", "a-correr").unwrap();
    let before: BTreeMap<_, _> = snapshot(&root)
        .into_iter()
        .filter(|(k, _)| k.starts_with(&b))
        .collect();
    tr(&root, "a0", "done").unwrap();
    let after: BTreeMap<_, _> = snapshot(&root)
        .into_iter()
        .filter(|(k, _)| k.starts_with(&b))
        .collect();
    assert_eq!(before, after);
    assert_eq!(state_of(&root, &a, "a0"), "done");
    assert_eq!(find_queue("b1", Some(&root)).unwrap(), b);
    assert_eq!(find_queue("a1", Some(&root)).unwrap(), a);
}

#[test]
fn repeated_program_queue_is_refused_and_unnamed_gets_suffix() {
    let root = tmp("repeat");
    create_queue(Some("prog-a"), "sequencial", None, &[], Some(&root), t0()).unwrap();
    let err = create_queue(Some("prog-a"), "sequencial", None, &[], Some(&root), t0()).unwrap_err();
    assert!(err.msg.contains("já existe"));
    let one = create_queue(None, "sequencial", None, &[], Some(&root), t0()).unwrap();
    let two = create_queue(None, "sequencial", None, &[], Some(&root), t0()).unwrap();
    assert_eq!(one, "fila-20261111-100000");
    assert!(two != one && two.starts_with(&one));
}

#[test]
fn register_keeps_state_and_appends_to_order() {
    let root = tmp("register");
    let fid = create_queue(
        Some("prog-a"),
        "sequencial",
        None,
        &order("x", 0)
            .into_iter()
            .chain(["x".to_string()])
            .collect::<Vec<_>>(),
        Some(&root),
        t0(),
    )
    .unwrap();
    tr(&root, "x", "a-correr").unwrap();
    let fields = vec![
        ("modelo".to_string(), Some("m".to_string())),
        ("worktree".to_string(), Some("w".to_string())),
        ("pane".to_string(), Some("3".to_string())),
    ];
    register(&fid, "x", Some(&root), t0(), &fields).unwrap();
    register(
        &fid,
        "novo",
        Some(&root),
        t0(),
        &vec![("modelo".into(), Some("m2".into()))],
    )
    .unwrap();
    let sp = read_sp_of(&fid, "x", Some(&root)).unwrap();
    assert_eq!(
        (
            sp["estado"].as_str(),
            sp["modelo"].as_str(),
            sp["worktree"].as_str(),
            sp["pane"].as_str()
        ),
        (Some("a-correr"), Some("m"), Some("w"), Some("3"))
    );
    assert_eq!(
        read_queue(&fid, Some(&root)).unwrap()["fila"]["ordem"],
        json!(["x", "novo"])
    );
    assert_eq!(state_of(&root, &fid, "novo"), "pendente");
    let err = register(
        &fid,
        "x",
        Some(&root),
        t0(),
        &vec![("estado".into(), Some("done".into()))],
    )
    .unwrap_err();
    assert!(err.msg.contains("campo"));
}

#[test]
fn bad_names_are_refused() {
    let root = tmp("names");
    let fid = create_queue(Some("prog-a"), "sequencial", None, &[], Some(&root), t0()).unwrap();
    let long = "x".repeat(200);
    for bad in [
        "..",
        "../fora",
        "a/b",
        "a\\b",
        "",
        ".oculto",
        "fila",
        "FILA",
        long.as_str(),
        "a b",
        "NUL",
        "con",
        "COM1",
        "lpt9.velho",
        "aux",
    ] {
        let err = register(&fid, bad, Some(&root), t0(), &vec![]).unwrap_err();
        assert!(err.msg.contains("inválido"), "{bad}: {}", err.msg);
    }
    assert!(!root.parent().unwrap().join("fora").exists());
}

#[test]
fn normal_path_sets_start_and_end() {
    let root = tmp("path");
    let fid = create_queue(
        Some("prog-a"),
        "sequencial",
        None,
        &["x".to_string()],
        Some(&root),
        t0(),
    )
    .unwrap();
    tr(&root, "x", "a-correr").unwrap();
    transition(
        "x",
        &Change {
            state: "pergunta",
            msg: Some("sequencial ou paralelo?"),
            now: t0(),
            force_done: false,
            fields: &vec![],
        },
        None,
        Some(&root),
    )
    .unwrap();
    assert_eq!(
        read_sp_of(&fid, "x", Some(&root)).unwrap()["msg"],
        "sequencial ou paralelo?"
    );
    tr(&root, "x", "a-correr").unwrap();
    let sp = read_sp_of(&fid, "x", Some(&root)).unwrap();
    assert!(sp["msg"].is_null() && sp["fim"].is_null());
    let end = Some(date(2026, 11, 11).at(11, 0, 0, 0));
    transition(
        "x",
        &Change {
            state: "done",
            msg: Some("ok"),
            now: end,
            force_done: false,
            fields: &vec![],
        },
        None,
        Some(&root),
    )
    .unwrap();
    let sp = read_sp_of(&fid, "x", Some(&root)).unwrap();
    assert_eq!(
        (
            sp["estado"].as_str(),
            sp["inicio"].as_str(),
            sp["fim"].as_str(),
            sp["msg"].as_str()
        ),
        (
            Some("done"),
            Some("2026-11-11T10:00:00"),
            Some("2026-11-11T11:00:00"),
            Some("ok")
        )
    );
}

#[test]
fn invalid_transition_writes_nothing() {
    let cases: Vec<(Vec<&str>, &str)> = vec![
        (vec![], "done"),
        (vec![], "pergunta"),
        (vec!["a-correr", "done"], "a-correr"),
        (vec!["a-correr", "done"], "pendente"),
        (vec!["a-correr", "falhou"], "done"),
        (vec!["a-correr", "bloqueado"], "done"),
        (vec!["a-correr"], "pendente"),
        (vec![], "inventado"),
    ];
    for (i, (path, bad)) in cases.into_iter().enumerate() {
        let root = tmp(&format!("invalid{i}"));
        create_queue(
            Some("prog-a"),
            "sequencial",
            None,
            &["x".to_string()],
            Some(&root),
            t0(),
        )
        .unwrap();
        for s in path {
            tr(&root, "x", s).unwrap();
        }
        let before = snapshot(&root);
        let err = transition(
            "x",
            &Change {
                state: bad,
                msg: Some("não devia ficar"),
                now: t0(),
                force_done: false,
                fields: &vec![],
            },
            None,
            Some(&root),
        )
        .unwrap_err();
        assert!(err.msg.contains("inválid"), "{bad}: {}", err.msg);
        assert_eq!(snapshot(&root), before);
    }
}

#[test]
fn blocked_and_failed_can_be_relaunched() {
    let root = tmp("relaunch");
    let fid = create_queue(
        Some("prog-a"),
        "sequencial",
        None,
        &["x".to_string()],
        Some(&root),
        t0(),
    )
    .unwrap();
    for s in [
        "a-correr",
        "bloqueado",
        "a-correr",
        "falhou",
        "pendente",
        "a-correr",
    ] {
        tr(&root, "x", s).unwrap();
    }
    assert_eq!(state_of(&root, &fid, "x"), "a-correr");
}

#[test]
fn unknown_slug_or_queue() {
    let root = tmp("unknown");
    two_queues(&root, 3);
    let before = snapshot(&root);
    assert!(tr(&root, "nao-existe", "a-correr")
        .unwrap_err()
        .contains("desconhecido"));
    assert!(find_queue("nao-existe", Some(&root.join("vazio")))
        .unwrap_err()
        .msg
        .contains("desconhecido"));
    let err = transition(
        "a0",
        &Change {
            state: "a-correr",
            msg: None,
            now: t0(),
            force_done: false,
            fields: &vec![],
        },
        Some("outra-fila"),
        Some(&root),
    )
    .unwrap_err();
    assert!(err.msg.contains("desconhecid"));
    assert_eq!(snapshot(&root), before);
}

#[test]
fn slug_in_two_queues_picks_the_unfinished_one() {
    let root = tmp("twoqueues");
    let old = create_queue(
        Some("velha"),
        "sequencial",
        None,
        &["x".to_string()],
        Some(&root),
        t0(),
    )
    .unwrap();
    tr(&root, "x", "a-correr").unwrap();
    tr(&root, "x", "falhou").unwrap();
    let later = Some(date(2026, 11, 11).at(12, 0, 0, 0));
    let new = create_queue(
        Some("nova"),
        "sequencial",
        None,
        &["x".to_string()],
        Some(&root),
        later,
    )
    .unwrap();
    assert_eq!(find_queue("x", Some(&root)).unwrap(), new);
    tr(&root, "x", "a-correr").unwrap();
    assert_eq!(state_of(&root, &new, "x"), "a-correr");
    assert_eq!(state_of(&root, &old, "x"), "falhou");
}

#[test]
fn global_cap_sums_all_queues() {
    let root = tmp("cap");
    let (a, _) = two_queues(&root, 3);
    let claim = |slug: &str, fields: Vec<(String, Option<String>)>| {
        claim_slot(slug, None, Some(&root), t0(), &fields).unwrap()
    };
    assert_eq!(MAX_PARALLEL, 3);
    assert_eq!(free_slots(Some(&root)), 3);
    assert!(claim("a0", vec![]) && claim("b0", vec![]));
    assert_eq!(free_slots(Some(&root)), 1);
    assert!(claim(
        "a1",
        vec![
            ("pane".into(), Some("9".into())),
            ("worktree".into(), Some("w".into()))
        ]
    ));
    assert_eq!(free_slots(Some(&root)), 0);
    let before = snapshot(&root);
    assert!(!claim("b1", vec![("pane".into(), Some("10".into()))]));
    assert!(tr(&root, "b1", "a-correr").unwrap_err().contains("vaga"));
    assert_eq!(snapshot(&root), before);
    tr(&root, "a0", "pergunta").unwrap();
    assert_eq!(free_slots(Some(&root)), 0);
    assert!(!claim("b1", vec![]));
    tr(&root, "a0", "a-correr").unwrap();
    tr(&root, "b0", "bloqueado").unwrap();
    assert_eq!(free_slots(Some(&root)), 1);
    assert!(claim("b1", vec![]));
    assert_eq!(free_slots(Some(&root)), 0);
    assert_eq!(read_sp_of(&a, "a1", Some(&root)).unwrap()["pane"], "9");
}

#[test]
fn free_slots_without_root_is_the_cap() {
    let root = tmp("noroot");
    assert_eq!(free_slots(Some(&root.join("nada"))), MAX_PARALLEL);
}

#[test]
fn claiming_from_a_final_state_is_invalid() {
    let root = tmp("final");
    create_queue(
        Some("prog-a"),
        "sequencial",
        None,
        &["x".to_string()],
        Some(&root),
        t0(),
    )
    .unwrap();
    tr(&root, "x", "a-correr").unwrap();
    tr(&root, "x", "done").unwrap();
    let err = claim_slot("x", None, Some(&root), t0(), &vec![]).unwrap_err();
    assert!(err.msg.contains("inválida"), "{}", err.msg);
}

#[test]
fn concurrent_claims_never_exceed_the_cap() {
    let root = tmp("race");
    two_queues(&root, 6);
    let slugs: Vec<String> = ["a", "b"]
        .iter()
        .flat_map(|p| (0..6).map(move |i| format!("{p}{i}")))
        .collect();
    let handles: Vec<_> = slugs
        .iter()
        .cloned()
        .map(|s| {
            let root = root.clone();
            std::thread::spawn(move || {
                claim_slot(&s, None, Some(&root), t0(), &vec![]).map(|won| (s, won))
            })
        })
        .collect();
    let mut won: Vec<String> = Vec::new();
    for h in handles {
        let (s, w) = h.join().unwrap().unwrap();
        if w {
            won.push(s);
        }
    }
    assert_eq!(won.len(), 3);
    assert_eq!(free_slots(Some(&root)), 0);
    let mut active: Vec<String> = queues(Some(&root))
        .iter()
        .flat_map(|q| q["sps"].as_array().unwrap().clone())
        .filter(|sp| sp["estado"] == "a-correr")
        .map(|sp| sp["slug"].as_str().unwrap().to_string())
        .collect();
    active.sort();
    won.sort();
    assert_eq!(active, won);
    assert!(snapshot(&root)
        .keys()
        .all(|k| !k.ends_with(".tmp") && !k.ends_with(".lock")));
}

#[test]
fn corrupt_json_is_an_error_holds_a_slot_and_is_not_rewritten() {
    let root = tmp("corrupt");
    let (a, _) = two_queues(&root, 3);
    let bad = root.join(&a).join("a0.json");
    std::fs::write(&bad, "{\"estado\": \"a-cor").unwrap();
    assert!(read_sp_of(&a, "a0", Some(&root))
        .unwrap_err()
        .msg
        .contains("ilegível"));
    assert!(tr(&root, "a0", "a-correr")
        .unwrap_err()
        .contains("ilegível"));
    assert_eq!(
        std::fs::read_to_string(&bad).unwrap(),
        "{\"estado\": \"a-cor"
    );
    assert_eq!(free_slots(Some(&root)), 2);
    let listed: BTreeMap<String, String> = queues(Some(&root))
        .iter()
        .flat_map(|q| q["sps"].as_array().unwrap().clone())
        .map(|sp| {
            (
                sp["slug"].as_str().unwrap().to_string(),
                sp["estado"].as_str().unwrap().to_string(),
            )
        })
        .collect();
    assert_eq!(listed["a0"], "ilegível");
    assert_eq!(listed["a1"], "pendente");
    tr(&root, "a1", "a-correr").unwrap();
}

#[test]
fn non_object_or_strange_state_is_unreadable() {
    let root = tmp("strange");
    let (a, _) = two_queues(&root, 3);
    std::fs::write(root.join(&a).join("a0.json"), "[1, 2]").unwrap();
    std::fs::write(root.join(&a).join("a1.json"), "{\"estado\": \"voando\"}").unwrap();
    for slug in ["a0", "a1"] {
        assert!(read_sp_of(&a, slug, Some(&root))
            .unwrap_err()
            .msg
            .contains("ilegível"));
    }
    assert_eq!(free_slots(Some(&root)), 1);
}

#[test]
fn corrupt_queue_json_shows_in_listing_without_panic() {
    let root = tmp("corruptqueue");
    let (a, b) = two_queues(&root, 3);
    std::fs::write(root.join(&a).join("fila.json"), "{lixo").unwrap();
    let by_id: BTreeMap<String, Value> = queues(Some(&root))
        .into_iter()
        .map(|q| (q["fila"].as_str().unwrap().to_string(), q))
        .collect();
    assert!(by_id[&a].get("erro").is_some());
    assert_eq!(by_id[&b]["sps"].as_array().unwrap().len(), 3);
    assert!(read_queue(&a, Some(&root))
        .unwrap_err()
        .msg
        .contains("ilegível"));
}

#[test]
fn active_queues_leaves_out_finished_ones() {
    let root = tmp("activeq");
    let (_, b) = two_queues(&root, 1);
    tr(&root, "a0", "a-correr").unwrap();
    tr(&root, "a0", "done").unwrap();
    let active: Vec<String> = active_queues(Some(&root))
        .iter()
        .map(|q| q["fila"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(active, vec![b]);
    assert_eq!(queues(Some(&root)).len(), 2);
}

#[test]
fn remove_queue_deletes_only_real_queues() {
    let root = tmp("remove");
    let (a, b) = two_queues(&root, 1);
    assert!(remove_queue(&a, Some(&root)).unwrap());
    assert!(!remove_queue(&a, Some(&root)).unwrap());
    assert!(root.join(&b).is_dir());
}

fn old_state(root: &Path, over: Value) -> PathBuf {
    let mut base = json!({
        "max": 5, "ate": null, "orcamento": null, "usados": 0, "feitos": ["f1"], "falhados": ["x1"], "saltados": [],
        "sessoes": {"s1": {"inicio": "2026-11-10T09:00:00", "painel": "12", "worktree": "C:/wt/s1"}},
        "projeto": null, "inicio": "2026-11-10T08:30:00", "commits": [], "concorrencia": 2, "programa": "mae-antiga"
    });
    for (k, v) in over.as_object().unwrap() {
        base[k] = v.clone();
    }
    let f = root.join("sp-fila-estado.json");
    std::fs::write(&f, serde_json::to_vec(&base).unwrap()).unwrap();
    f
}

#[test]
fn migrates_old_state_and_keeps_the_file() {
    let tmp_root = tmp("migrate");
    let old = old_state(&tmp_root, json!({}));
    let before = std::fs::read(&old).unwrap();
    let root = tmp_root.join("filas");
    let fid = migrate_old(Some(&old), Some(&root), None).unwrap().unwrap();
    assert_eq!(fid, "mae-antiga");
    assert_eq!(std::fs::read(&old).unwrap(), before);
    let data = read_queue(&fid, Some(&root)).unwrap();
    assert_eq!(data["fila"]["modo"], "paralelo");
    assert_eq!(data["fila"]["limites"]["max"], 5);
    let states: BTreeMap<String, String> = data["sps"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v["estado"].as_str().unwrap().to_string()))
        .collect();
    let expected: BTreeMap<String, String> = [("f1", "done"), ("x1", "falhou"), ("s1", "a-correr")]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    assert_eq!(states, expected);
    let s1 = &data["sps"]["s1"];
    assert_eq!(
        (
            s1["pane"].as_str(),
            s1["worktree"].as_str(),
            s1["inicio"].as_str()
        ),
        (Some("12"), Some("C:/wt/s1"), Some("2026-11-10T09:00:00"))
    );
    assert_eq!(free_slots(Some(&root)), 2);
}

#[test]
fn migrates_launched_format_without_program() {
    let tmp_root = tmp("migrate-launched");
    let old = old_state(
        &tmp_root,
        json!({"programa": null, "sessoes": {}, "lancado": "unico", "concorrencia": 1}),
    );
    let root = tmp_root.join("filas");
    let fid = migrate_old(Some(&old), Some(&root), None).unwrap().unwrap();
    assert_eq!(fid, "fila-20261110-083000");
    let data = read_queue(&fid, Some(&root)).unwrap();
    assert_eq!(data["fila"]["modo"], "sequencial");
    assert_eq!(data["sps"]["unico"]["estado"], "a-correr");
}

#[test]
fn migration_without_old_file_does_nothing() {
    let tmp_root = tmp("migrate-none");
    let root = tmp_root.join("filas");
    assert_eq!(
        migrate_old(Some(&tmp_root.join("nao-ha.json")), Some(&root), None).unwrap(),
        None
    );
    assert!(!root.exists());
}

#[test]
fn migration_refused_with_clear_message() {
    let many: serde_json::Map<String, Value> =
        (0..4).map(|i| (format!("s{i}"), json!({}))).collect();
    let cases: Vec<(String, &str)> = vec![
        ("{lixo".into(), "ilegível"),
        ("[1, 2]".into(), "formato"),
        ("{\"qualquer\": 1}".into(), "formato"),
        (
            json!({"sessoes": {"../fora": {}}, "inicio": "2026-11-10T08:30:00"}).to_string(),
            "inválido",
        ),
        (
            json!({"sessoes": many, "inicio": "2026-11-10T08:30:00"}).to_string(),
            "teto",
        ),
        (
            json!({"sessoes": {"s1": {}}, "concorrencia": "muitos", "programa": "mae-x"})
                .to_string(),
            "formato",
        ),
        (
            json!({"sessoes": {}, "lancado": ["a", "b"], "programa": "mae-x"}).to_string(),
            "formato",
        ),
        (
            json!({"sessoes": {}, "feitos": [["a"], {"b": 1}], "programa": "mae-x"}).to_string(),
            "formato",
        ),
        (
            json!({"sessoes": {}, "feitos": "abc", "programa": "mae-x"}).to_string(),
            "formato",
        ),
        (
            json!({"sessoes": {"s1": {}}, "programa": ["mae-x"]}).to_string(),
            "inválido",
        ),
    ];
    for (i, (content, hint)) in cases.into_iter().enumerate() {
        let tmp_root = tmp(&format!("migrate-bad{i}"));
        let old = tmp_root.join("sp-fila-estado.json");
        std::fs::write(&old, &content).unwrap();
        let root = tmp_root.join("filas");
        let err = migrate_old(Some(&old), Some(&root), None).unwrap_err();
        assert!(err.msg.contains(hint), "{content}: {}", err.msg);
        assert_eq!(std::fs::read_to_string(&old).unwrap(), content);
        if root.exists() {
            let stray: Vec<String> = snapshot(&root)
                .into_keys()
                .filter(|k| !k.ends_with("estado.lock"))
                .collect();
            assert!(stray.is_empty(), "{stray:?}");
        }
    }
}

#[test]
fn repeated_migration_is_refused() {
    let tmp_root = tmp("migrate-twice");
    let old = old_state(&tmp_root, json!({}));
    let root = tmp_root.join("filas");
    migrate_old(Some(&old), Some(&root), None).unwrap();
    let before = snapshot(&root);
    let err = migrate_old(Some(&old), Some(&root), None).unwrap_err();
    assert!(err.msg.contains("já"), "{}", err.msg);
    assert_eq!(snapshot(&root), before);
}
