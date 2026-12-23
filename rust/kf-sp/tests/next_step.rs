use kf_sp::next_step::{
    decide, Facts, Pr, Remote, Repair, Review, Step, EC_BEHIND, EC_CONFLICT, EC_RED_CI,
};

fn facts(status: &str, missing: &[&str]) -> Facts {
    Facts {
        slug: "s".into(),
        sp: "/sps/s.md".into(),
        status: status.into(),
        missing: missing.iter().map(|m| m.to_string()).collect(),
        review_required: true,
        gates_declared: true,
        pr_allowed: true,
        merge_allowed: true,
        review: Review {
            findings: "/w/s.achados.md".into(),
            verdict_file: "/w/s.veredicto".into(),
            ..Review::default()
        },
        ..Facts::default()
    }
}

fn remote(pr: Pr) -> Option<Remote> {
    Some(Remote {
        dir: "/w".into(),
        base: "origin/main".into(),
        dirty: false,
        behind: false,
        full_gate: true,
        pr,
        pr_id: "7".into(),
        pr_repo: "o/r".into(),
    })
}

fn open_pr(state: &str) -> Option<Remote> {
    remote(Pr::Open {
        state: state.into(),
        detail: "detail".into(),
    })
}

fn opened(phase: &str, step: &str, idempotent: bool) -> Option<(String, String, bool)> {
    Some((phase.into(), step.into(), idempotent))
}

const ALL: [&str; 5] = ["entender", "plano", "fazer", "verificar", "ship"];

fn ec(s: &Step) -> Option<&str> {
    s.block.as_ref()?.ec.as_deref()
}

type Case = (
    &'static str,
    Facts,
    &'static str,
    &'static str,
    bool,
    Option<&'static str>,
);

fn table() -> Vec<Case> {
    let verify = || facts("Doing", &ALL[3..]);
    let gated = || Facts {
        gated: true,
        ..verify()
    };
    let ship = |r: Option<Remote>| Facts {
        remote: r,
        ..facts("Doing", &ALL[4..])
    };
    let with_verdict = |v: &str| {
        let mut f = gated();
        f.review.verdict = Some(v.into());
        f
    };
    vec![
        (
            "todo not approved",
            Facts {
                needs_approval: true,
                ..facts("TODO", &ALL)
            },
            "arranque",
            "kf sp-resumo s",
            true,
            None,
        ),
        (
            "todo waiting",
            Facts {
                waiting: vec!["other".into()],
                ..facts("TODO", &ALL)
            },
            "arranque",
            "kf sp-move s --start",
            true,
            None,
        ),
        (
            "todo ready",
            facts("TODO", &ALL),
            "arranque",
            "kf sp-move s --start",
            false,
            None,
        ),
        (
            "understand not started",
            facts("Doing", &ALL),
            "entender",
            "kf sp-journal passo entender/dr --slug s",
            false,
            None,
        ),
        (
            "understand open",
            Facts {
                open: opened("dr", "dr", true),
                ..facts("Doing", &ALL)
            },
            "entender",
            "kf sp-journal fim --slug s",
            false,
            None,
        ),
        (
            "plan open without a plan",
            Facts {
                open: opened("plano", "dp", true),
                plan_gap: Some("no plan".into()),
                ..facts("Doing", &ALL[1..])
            },
            "plano",
            "kf sp-journal fim --slug s",
            true,
            None,
        ),
        (
            "work without a plan",
            Facts {
                plan_gap: Some("no plan".into()),
                ..facts("Doing", &ALL[2..])
            },
            "fazer",
            "kf sp-journal passo fazer/da --slug s",
            true,
            None,
        ),
        (
            "work open",
            Facts {
                open: opened("fazer", "p1", true),
                ..facts("Doing", &ALL[2..])
            },
            "fazer",
            "kf sp-journal fim --slug s",
            false,
            None,
        ),
        (
            "unsafe step left open",
            Facts {
                open: opened("fazer", "p1", false),
                ..facts("Doing", &ALL[2..])
            },
            "fazer",
            "kf sp-journal revertido --fase fazer --passo p1 --slug s",
            true,
            None,
        ),
        (
            "sp gates not proven",
            verify(),
            "verificar",
            "kf sp-gates s",
            false,
            None,
        ),
        (
            "an open gates step never proves itself",
            Facts {
                open: opened("verificar", "gates", true),
                ..verify()
            },
            "verificar",
            "kf sp-gates s",
            false,
            None,
        ),
        (
            "gates green and not recorded",
            Facts {
                gates_green: true,
                ..verify()
            },
            "verificar",
            "kf sp-journal passo verificar/gates --slug s",
            false,
            None,
        ),
        (
            "gates green and open",
            Facts {
                gates_green: true,
                open: opened("verificar", "gates", true),
                ..verify()
            },
            "verificar",
            "kf sp-journal fim --slug s",
            false,
            None,
        ),
        (
            "repo gate not proven",
            Facts {
                remote: remote(Pr::Missing { pushed: false }),
                ..verify()
            },
            "verificar",
            "kf gate --full --repo /w",
            false,
            None,
        ),
        (
            "repo gate with uncommitted work",
            {
                let mut f = Facts {
                    remote: remote(Pr::Missing { pushed: false }),
                    ..verify()
                };
                f.remote.as_mut().unwrap().dirty = true;
                f
            },
            "verificar",
            "git -C /w status --short",
            true,
            None,
        ),
        (
            "repo gate on a branch behind the base",
            {
                let mut f = Facts {
                    remote: remote(Pr::Missing { pushed: false }),
                    ..verify()
                };
                f.remote.as_mut().unwrap().behind = true;
                f
            },
            "verificar",
            "git -C /w merge origin/main",
            true,
            Some(EC_BEHIND),
        ),
        (
            "review missing",
            Facts {
                remote: remote(Pr::Missing { pushed: false }),
                ..gated()
            },
            "verificar",
            "kf sp-revisor --sp /sps/s.md --achados /w/s.achados.md --base origin/main --cwd /w",
            false,
            None,
        ),
        (
            "review with uncommitted work",
            {
                let mut f = Facts {
                    remote: remote(Pr::Missing { pushed: false }),
                    ..gated()
                };
                f.remote.as_mut().unwrap().dirty = true;
                f
            },
            "verificar",
            "git -C /w status --short",
            true,
            None,
        ),
        (
            "findings not judged",
            {
                let mut f = gated();
                f.review.findings_pending = true;
                f
            },
            "verificar",
            "kf auditar ciclo /w/s.veredicto --achados /w/s.achados.md",
            false,
            None,
        ),
        (
            "review asks for fixes",
            with_verdict("CORRIGIR"),
            "verificar",
            "kf sp-revisor --sp /sps/s.md --achados /w/s.achados.md",
            false,
            None,
        ),
        (
            "review escalated",
            with_verdict("ESCALAR"),
            "verificar",
            "kf sp-revisor --sp /sps/s.md --achados /w/s.achados.md",
            true,
            None,
        ),
        (
            "review approved",
            with_verdict("APROVADO"),
            "verificar",
            "kf sp-journal done --fase review --evidencia /w/s.veredicto --slug s",
            false,
            None,
        ),
        (
            "ship without a repo",
            ship(None),
            "ship",
            "kf sp-journal passo ship/commit --slug s",
            false,
            None,
        ),
        (
            "branch not pushed",
            ship(remote(Pr::Missing { pushed: false })),
            "ship",
            "git -C /w push -u origin HEAD",
            false,
            None,
        ),
        (
            "no pull request",
            ship(remote(Pr::Missing { pushed: true })),
            "ship",
            "kf pr-corpo /sps/s.md --review /w/s.veredicto --repo /w --base origin/main --criar",
            false,
            None,
        ),
        (
            "pull request not allowed",
            Facts {
                pr_allowed: false,
                ..ship(remote(Pr::Missing { pushed: false }))
            },
            "ship",
            "git -C /w push -u origin HEAD",
            true,
            None,
        ),
        (
            "ci running",
            ship(open_pr("pendente")),
            "ship",
            "kf ci-watch 7 --repo o/r",
            false,
            None,
        ),
        (
            "ci red",
            ship(open_pr("erro")),
            "ship",
            "kf ci-watch 7 --repo o/r",
            true,
            Some(EC_RED_CI),
        ),
        (
            "conflict",
            ship(open_pr("conflito")),
            "ship",
            "git -C /w merge origin/main",
            true,
            Some(EC_CONFLICT),
        ),
        (
            "waiting for a human review",
            ship(open_pr("aguarda-review")),
            "ship",
            "kf pr-fechar 7 --sp s --repo /w",
            true,
            None,
        ),
        (
            "ci green",
            ship(open_pr("pronto")),
            "ship",
            "kf pr-fechar 7 --sp s --repo /w",
            false,
            None,
        ),
        (
            "merge not allowed",
            Facts {
                merge_allowed: false,
                ..ship(open_pr("pronto"))
            },
            "ship",
            "kf pr-fechar 7 --sp s --repo /w",
            true,
            None,
        ),
        (
            "merged and not recorded",
            Facts {
                repairs: vec![worktree_repair()],
                ..ship(remote(Pr::Merged))
            },
            "ship",
            "kf pr-fechar 7 --sp s --repo /w",
            false,
            None,
        ),
        (
            "closed without merge",
            ship(remote(Pr::Closed)),
            "ship",
            "kf pr-corpo /sps/s.md --review /w/s.veredicto --repo /w --base origin/main --criar",
            true,
            None,
        ),
        (
            "gh failed",
            ship(remote(Pr::Unknown("no network".into()))),
            "ship",
            "gh auth status",
            true,
            None,
        ),
        (
            "worktree missing",
            Facts {
                repairs: vec![worktree_repair()],
                ..facts("Doing", &ALL[2..])
            },
            "fazer",
            "git worktree add x",
            true,
            Some("EC-042"),
        ),
        (
            "closing gaps",
            Facts {
                gaps: vec!["no proof".into()],
                ..facts("Doing", &[])
            },
            "fecho",
            "kf sp-fechar s",
            true,
            None,
        ),
        (
            "ready to close",
            facts("Doing", &[]),
            "fecho",
            "kf sp-fechar s",
            false,
            None,
        ),
    ]
}

fn worktree_repair() -> Repair {
    Repair {
        ec: "EC-042".into(),
        what: "no worktree".into(),
        cmd: "git worktree add x".into(),
    }
}

#[test]
fn every_state_gives_one_exact_command() {
    for (name, f, phase, cmd, blocked, code) in table() {
        let s = decide(&f);
        assert_eq!(s.phase.as_deref(), Some(phase), "{name}: {s:?}");
        let got = s.cmd.clone().unwrap().replace(" --raiz /w", "");
        assert_eq!(got, cmd, "{name}");
        assert_eq!(s.block.is_some(), blocked, "{name}: {s:?}");
        assert_eq!(ec(&s), code, "{name}");
        assert!(!s.why.is_empty(), "{name}");
        assert!(!got.contains('<'), "{name}: placeholder in {got}");
    }
}

#[test]
fn ec_059_red_ci_says_which_job_failed_and_how_to_read_it() {
    let s = decide(&Facts {
        remote: open_pr("erro"),
        ..facts("Doing", &["ship"])
    });
    let v = s.to_json();
    assert_eq!(v["bloqueio"]["ec"], "EC-059");
    assert!(v["bloqueio"]["texto"].as_str().unwrap().contains("detail"));
    assert_eq!(v["cmd"], "kf ci-watch 7 --repo o/r");
}

#[test]
fn a_done_sp_has_no_command() {
    let s = decide(&facts("Done", &[]));
    assert_eq!(s.cmd, None);
    assert_eq!(s.block, None);
    assert!(s.to_text().contains("s\n"));
}

#[test]
fn journal_commands_name_the_worktree_and_paths_with_spaces_are_quoted() {
    let mut f = facts("Doing", &ALL);
    f.remote = remote(Pr::Missing { pushed: false });
    f.remote.as_mut().unwrap().dir = "/my work".into();
    assert_eq!(
        decide(&f).cmd.unwrap(),
        "kf sp-journal passo entender/dr --slug s --raiz \"/my work\""
    );
}

#[test]
fn a_small_sp_opens_the_pull_request_without_review() {
    let f = Facts {
        review_required: false,
        remote: remote(Pr::Missing { pushed: true }),
        ..facts("Doing", &["ship"])
    };
    assert!(decide(&f).cmd.unwrap().contains("--sem-review"));
}
