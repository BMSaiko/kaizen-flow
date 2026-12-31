#![cfg(test)]
#![cfg(unix)]

use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const SLUG: &str = "demo-cycle-2026-12-22";
const URL: &str = "https://github.com/o/demo/pull/7";
const MAX_TURNS: usize = 60;

const GH: &str = r#"#!/bin/sh
state=$(cat "$FAKE/pr" 2>/dev/null)
mergeable=MERGEABLE
if [ -f "$FAKE/advanced" ] && ! git -C "$FAKE/../origin.git" merge-base --is-ancestor main agent/demo-cycle; then
  mergeable=CONFLICTING
fi
case "$1 $2" in
  "pr list") [ -n "$state" ] && echo '[{"url":"https://github.com/o/demo/pull/7"}]' || echo '[]' ;;
  "pr create") case "$4" in origin/*) exit 1 ;; esac; echo OPEN > "$FAKE/pr"; echo https://github.com/o/demo/pull/7 ;;
  "pr merge") echo MERGED > "$FAKE/pr" ;;
  "api "*) echo "HTTP 404" >&2; exit 1 ;;
  "pr view") echo "{\"number\":7,\"headRefOid\":\"abcdef1\",\"baseRefName\":\"main\",\"changedFiles\":0,\"url\":\"https://github.com/o/demo/pull/7\",\"state\":\"$state\",\"mergedAt\":\"2026-12-22T10:00:00Z\",\"mergeable\":\"$mergeable\",\"mergeStateStatus\":\"CLEAN\",\"reviewDecision\":\"\",\"headRefName\":\"agent/demo-cycle\",\"statusCheckRollup\":$(cat "$FAKE/checks" 2>/dev/null || echo '[{"name":"t","status":"COMPLETED","conclusion":"SUCCESS"}]')}" ;;
esac
"#;

const SP: &str = "---\nstatus: TODO\ncreated: 2026-12-22T00:00:00Z\nupdated: 2026-12-22T00:00:00Z\nphase: SP\nslug: demo-cycle-2026-12-22\ndate: 2026-12-22\nproject: demo\npriority: P1\nmodo: auto\nescalao: grande\ncommit: auto\npush: auto\npr: auto\nmerge: auto\ngates:\n  - cmd: \"true\"\n---\n# Super Prompt - demo\n\n## 1. Role\nEngineer.\n\n## 2. Context\nDemo.\n\n## 3. Objective (single sentence)\nChange a.txt.\n\n## 4. Success criteria (verifiable)\n- a.txt changed.\n\n## 5. Constraints / invariants\n- none.\n\n## 6. Seams (public interfaces to test / change)\n- a.txt.\n\n## 7. Steps (numbered, ordered)\n1. Change it.\n\n## 8. Done-when\nChanged.\n\n## Decisões\n- none.\n";

struct World {
    base: tempfile::TempDir,
    cwd: PathBuf,
    log: Vec<String>,
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn program(path: &Path, text: &str) {
    write(path, text);
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
}

fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

fn snapshot(dir: &Path, out: &mut BTreeMap<PathBuf, Vec<u8>>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            snapshot(&p, out);
        } else {
            out.insert(p.clone(), fs::read(&p).unwrap_or_default());
        }
    }
}

impl World {
    fn new(with_repo: bool) -> World {
        let base = tempfile::tempdir().unwrap();
        let root = base.path().canonicalize().unwrap();
        write(
            &root.join("home/.gitconfig"),
            "[maintenance]\n\tauto = false\n[gc]\n\tauto = 0\n[receive]\n\tautogc = false\n",
        );
        program(&root.join("bin/gh"), GH);
        std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_kf"), root.join("bin/kf")).unwrap();
        write(&root.join(format!("sps/demo/TODO/{SLUG}.md")), SP);
        let w = World {
            cwd: root.join("vault"),
            base,
            log: Vec::new(),
        };
        w.seed(&root.join("vault"), "{}");
        let models = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../core/.claude/modelos.json");
        let models = fs::read_to_string(models).unwrap();
        write(&root.join("vault/.claude/modelos.json"), &models);
        if with_repo {
            let repo = root.join("code/demo");
            w.seed(
                &repo,
                r#"{"desenvolvimento":{"metodo":"worktree-pr","ramo_principal":"main","pr_merge":"auto-se-verde"},"gate":{"full":["true"]}}"#,
            );
            w.ok(&format!(
                "git init -q --bare {0}/origin.git && git -C {1} remote add origin {0}/origin.git && git -C {1} push -q origin main && git -C {1} fetch -q",
                root.display(),
                repo.display()
            ));
        }
        w
    }

    fn seed(&self, dir: &Path, config: &str) {
        write(&dir.join("kaizen.config.json"), config);
        write(&dir.join("a.txt"), "a\n");
        write(&dir.join(".gitignore"), ".kaizen/\n.claude/\n");
        let d = dir.display();
        self.ok(&format!(
            "git init -q -b main {d} && git -C {d} add . && git -C {d} commit -q -m seed"
        ));
    }

    fn path(&self, rel: &str) -> PathBuf {
        self.base.path().canonicalize().unwrap().join(rel)
    }

    fn shell(&self, line: &str) -> Output {
        let root = self.path("");
        let path = std::env::var("PATH").unwrap_or_default();
        let cwd = if self.cwd.is_dir() { &self.cwd } else { &root };
        Command::new("sh")
            .args(["-c", line])
            .current_dir(cwd)
            .env_clear()
            .env("PATH", format!("{}:{path}", root.join("bin").display()))
            .env("HOME", root.join("home"))
            .env("FAKE", root.join("home"))
            .env("KF_SP_ROOT", root.join("sps"))
            .env("SB_CODE_ROOT", root.join("code"))
            .env("SB_LOOPS_DIR", root.join("loops"))
            .env("SP_FILA_ROOT", root.join("queue"))
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@t")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@t")
            .output()
            .unwrap()
    }

    fn ok(&self, line: &str) -> String {
        let o = self.shell(line);
        assert!(o.status.success(), "{line}: {}\n{:#?}", text(&o), self.log);
        text(&o)
    }

    fn next(&self) -> Value {
        let mut before = BTreeMap::new();
        snapshot(&self.path(""), &mut before);
        let o = self.shell(&format!("kf next {SLUG} --json"));
        assert!(o.status.success(), "{}\n{:#?}", text(&o), self.log);
        let mut after = BTreeMap::new();
        snapshot(&self.path(""), &mut after);
        let changed: Vec<_> = after
            .iter()
            .filter(|(p, c)| before.get(*p) != Some(c))
            .map(|(p, _)| p)
            .collect();
        assert!(changed.is_empty(), "kf next wrote {changed:?}");
        let removed: Vec<_> = before.keys().filter(|p| !after.contains_key(*p)).collect();
        assert!(removed.is_empty(), "kf next removed {removed:?}");
        serde_json::from_slice(&o.stdout).unwrap()
    }

    fn append(&self, extra: &str) {
        let p = self.path(&format!("sps/demo/Doing/{SLUG}.md"));
        let t = fs::read_to_string(&p).unwrap();
        fs::write(p, t + extra).unwrap();
    }

    fn unblock(&self, block: &str) -> bool {
        if block.contains("sp-aprovar") {
            self.ok(&format!("kf sp-aprovar {SLUG} --rondas 1"));
        } else if block.contains("plano") || block.contains("Cortes") {
            write(
                &self.path(&format!("sps/demo/plans/_approved/_PLAN_{SLUG}.md")),
                &format!("# Plan {SLUG}\n\n## Cortes\n- nenhum: demo\n"),
            );
        } else if block.contains("commitar") {
            let d = self.path("code-wt/demo-cycle");
            self.ok(&format!(
                "git -C {0} add -A && git -C {0} commit -q -m work",
                d.display()
            ));
        } else if block.contains("FALTA") {
            self.append(&format!("\n## Report\n{URL}\n\n## Docs\nDocs: skip — demo\n\n## Prova de done\nDocs: skip — demo\n- gate true\n\n## Reflect\nReflect fazer: sem patch\n"));
        } else {
            return false;
        }
        true
    }

    fn drive(&mut self) {
        self.drive_until(|_| false);
    }

    fn configure(&self, config: &str) {
        let repo = self.path("code/demo");
        write(&repo.join("kaizen.config.json"), config);
        self.ok(&format!(
            "git -C {0} commit -q -am config && git -C {0} push -q origin main",
            repo.display()
        ));
    }

    fn drive_until(&mut self, stop: fn(&Value) -> bool) -> Value {
        for _ in 0..MAX_TURNS {
            let v = self.next();
            let Some(cmd) = v["cmd"].as_str() else {
                return v;
            };
            self.log.push(format!("{} | {cmd}", v["fase"]));
            if stop(&v) {
                return v;
            }
            let last = self.log.last().unwrap();
            let repeated = self.log.iter().rev().take_while(|l| *l == last).count();
            assert!(repeated < 4, "stuck: {:#?}", self.log);
            let block = &v["bloqueio"];
            if !block.is_null() && block["ec"].is_null() {
                let t = block["texto"].as_str().unwrap();
                assert!(self.unblock(t), "unexpected block {v}\n{:#?}", self.log);
                continue;
            }
            let wt = self.path("code-wt/demo-cycle");
            if v["fase"] == "fazer" && cmd.contains(" fim ") && wt.is_dir() {
                write(&wt.join("a.txt"), "changed\n");
            }
            let o = self.shell(cmd);
            assert!(o.status.success(), "{cmd}: {}\n{:#?}", text(&o), self.log);
        }
        panic!("no end after {MAX_TURNS} turns: {:#?}", self.log);
    }

    fn ran(&self, part: &str) -> usize {
        self.log.iter().filter(|l| l.contains(part)).count()
    }

    fn assert_done(&self) {
        assert!(
            self.path(&format!("sps/demo/Done/{SLUG}.md")).is_file(),
            "{:#?}",
            self.log
        );
    }
}

#[test]
fn an_sp_without_a_repo_closes_by_running_only_what_kf_next_says() {
    let mut w = World::new(false);
    w.drive();
    w.assert_done();
}

#[test]
fn an_sp_with_a_repo_goes_from_todo_to_merged_by_running_only_what_kf_next_says() {
    let mut w = World::new(true);
    w.drive();
    w.assert_done();
    for part in [
        "worktree add",
        "gate --full",
        "push -u",
        "pr-corpo",
        "pr-fechar",
    ] {
        assert!(w.ran(part) > 0, "{part}: {:#?}", w.log);
    }
    assert_eq!(w.ran("gate --full"), 1, "{:#?}", w.log);
}

#[test]
fn without_an_active_sp_the_top_todo_comes_next_and_an_empty_queue_is_not_an_error() {
    let w = World::new(false);
    let v: Value = serde_json::from_str(&w.ok("kf next --json")).unwrap();
    assert_eq!(v["sp"], SLUG);
    fs::remove_file(w.path(&format!("sps/demo/TODO/{SLUG}.md"))).unwrap();
    assert_eq!(w.ok("kf next").trim(), "nada a fazer");
    let o = w.shell("kf next missing");
    assert_eq!(o.status.code(), Some(1));
}

#[test]
fn a_worktree_on_the_wrong_branch_gets_the_command_that_repairs_it() {
    let mut w = World::new(true);
    w.ok(&format!("kf sp-aprovar {SLUG} --rondas 1"));
    w.ok(&format!("kf sp-move {SLUG} --start"));
    let v = w.next();
    assert_eq!(v["bloqueio"]["ec"], "EC-042", "{v}");
    w.ok(v["cmd"].as_str().unwrap());
    assert!(w.next()["bloqueio"].is_null());
    w.cwd = w.path("code/demo");
    w.ok("git checkout -q -b stray");
    w.ok(&format!(
        "git worktree remove --force {}",
        w.path("code-wt/demo-cycle").display()
    ));
    let v = w.next();
    assert_eq!(v["bloqueio"]["ec"], "EC-024", "{v}");
    w.ok(v["cmd"].as_str().unwrap());
    assert_eq!(w.ok("git branch --show-current").trim(), "main");
}

#[test]
fn the_michi_skill_stays_a_pointer_to_kf_next() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for copy in ["core/skills/michi", ".claude/skills/michi"] {
        let skill = fs::read_to_string(root.join(copy).join("SKILL.md")).unwrap();
        assert!(skill.len() <= 1536, "{copy}: {} bytes", skill.len());
        assert!(skill.contains("kf next"), "{copy}");
        assert!(root.join(copy).join("references/michi-ciclo.md").is_file());
    }
}

#[test]
fn a_long_slug_worktree_made_by_sb_worktree_is_not_reported_as_wrong_branch() {
    let long = "demo-a-rather-long-story-name-for-the-worktree-2026-12-22";
    let mut w = World::new(true);
    fs::remove_file(w.path(&format!("sps/demo/TODO/{SLUG}.md"))).unwrap();
    write(
        &w.path(&format!("sps/demo/TODO/{long}.md")),
        &SP.replace(SLUG, long),
    );
    w.ok(&format!("kf sp-aprovar {long} --rondas 1"));
    w.ok(&format!("kf sp-move {long} --start"));
    w.cwd = w.path("code/demo");
    w.ok(&format!("kf sb-worktree ensure {long}"));
    let v: Value = serde_json::from_str(&w.ok(&format!("kf next {long} --json"))).unwrap();
    assert!(v["bloqueio"]["ec"].is_null(), "{v}");
}

#[test]
fn a_pull_request_quoted_outside_the_report_is_not_the_one_of_this_sp() {
    let mut w = World::new(true);
    let todo = w.path(&format!("sps/demo/TODO/{SLUG}.md"));
    write(
        &todo,
        &SP.replace("Demo.\n", "See https://github.com/o/demo/pull/3.\n"),
    );
    w.ok(&format!("kf sp-aprovar {SLUG} --rondas 1"));
    for _ in 0..MAX_TURNS {
        let v = w.next();
        let cmd = v["cmd"].as_str().unwrap().to_string();
        assert!(!cmd.contains("pr-fechar 3"), "{v}");
        if cmd.contains("push -u") || cmd.contains("pr-corpo") {
            return;
        }
        let block = &v["bloqueio"];
        if !block.is_null() && block["ec"].is_null() {
            assert!(w.unblock(block["texto"].as_str().unwrap()), "{v}");
            continue;
        }
        let wt = w.path("code-wt/demo-cycle");
        if v["fase"] == "fazer" && cmd.contains(" fim ") && wt.is_dir() {
            write(&wt.join("a.txt"), "changed\n");
        }
        w.shell(&cmd);
        w.log.push(cmd);
    }
    panic!("ship never reached: {:#?}", w.log);
}

fn closes_pr(v: &Value) -> bool {
    v["cmd"].as_str().unwrap().contains("pr-fechar")
}

#[test]
fn a_repo_without_ci_still_reaches_the_merge() {
    let mut w = World::new(true);
    write(&w.path("home/checks"), "[]");
    let v = w.drive_until(closes_pr);
    assert!(v["bloqueio"].is_null(), "{v}");
}

#[test]
fn a_quality_profile_gets_its_proofs_and_merges() {
    let mut w = World::new(true);
    w.configure(r#"{"desenvolvimento":{"metodo":"worktree-pr","ramo_principal":"main","pr_merge":"auto-se-verde"},"gate":{"full":["true"]},"qualidade":{"bloqueantes":["true"]}}"#);
    w.drive();
    w.assert_done();
    assert!(w.ran("--auditoria-relatorio") > 0, "{:#?}", w.log);
    assert_eq!(
        fs::read_to_string(w.path("home/pr")).unwrap().trim(),
        "MERGED"
    );
}

#[test]
fn a_repo_that_asks_before_merging_blocks_until_a_human_merges() {
    for config in [
        r#"{"desenvolvimento":{"metodo":"worktree-pr","ramo_principal":"main","pr_merge":"pergunta"}}"#,
        "{}",
    ] {
        let mut w = World::new(true);
        w.configure(config);
        let v = w.drive_until(|v| {
            v["bloqueio"]["texto"]
                .as_str()
                .is_some_and(|t| t.contains("merge"))
        });
        assert!(v["bloqueio"]["ec"].is_null(), "{v}");
        write(&w.path("home/pr"), "MERGED");
        w.drive();
        w.assert_done();
    }
}

#[test]
fn a_repo_without_origin_closes_without_a_push() {
    let mut w = World::new(true);
    w.ok(&format!(
        "git -C {} remote remove origin",
        w.path("code/demo").display()
    ));
    w.drive();
    w.assert_done();
    assert_eq!(w.ran(" push "), 0, "{:#?}", w.log);
}

#[test]
fn a_worktree_moved_to_another_branch_is_switched_back() {
    let w = World::new(true);
    w.ok(&format!("kf sp-aprovar {SLUG} --rondas 1"));
    w.ok(&format!("kf sp-move {SLUG} --start"));
    w.ok(w.next()["cmd"].as_str().unwrap());
    let wt = w.path("code-wt/demo-cycle").display().to_string();
    w.ok(&format!("git -C {wt} switch -q -c stray"));
    let v = w.next();
    assert_eq!(v["bloqueio"]["ec"], "EC-041", "{v}");
    w.ok(v["cmd"].as_str().unwrap());
    assert_eq!(
        w.ok(&format!("git -C {wt} branch --show-current")).trim(),
        "agent/demo-cycle"
    );
    assert!(w.next()["bloqueio"].is_null());
}

#[test]
fn an_sp_in_doing_comes_before_the_queue_from_any_folder() {
    let mut w = World::new(true);
    for other in ["demo-second-2026-12-22", "demo-third-2026-12-22"] {
        write(
            &w.path(&format!("sps/demo/TODO/{other}.md")),
            &SP.replace(SLUG, other)
                .replace("priority: P1", "priority: P0"),
        );
    }
    w.ok(&format!("kf sp-aprovar {SLUG} --rondas 1"));
    w.ok(&format!("kf sp-move {SLUG} --start"));
    w.cwd = w.path("code/demo");
    let v: Value = serde_json::from_str(&w.ok("kf next --json")).unwrap();
    assert_eq!(v["sp"], SLUG);
    w.ok("kf sp-aprovar demo-second-2026-12-22 --rondas 1");
    w.ok("kf sp-move demo-second-2026-12-22 --start");
    let o = w.shell("kf next --json");
    assert_eq!(o.status.code(), Some(1));
    for slug in [SLUG, "demo-second-2026-12-22"] {
        assert!(text(&o).contains(slug), "{}", text(&o));
    }
}

#[test]
fn a_conflict_seen_only_by_github_brings_the_new_base_and_ends() {
    let mut w = World::new(true);
    w.drive_until(|v| v["cmd"].as_str().unwrap().contains("pr-corpo"));
    let root = w.path("").display().to_string();
    w.ok(&format!(
        "git clone -q -b main {root}/origin.git {root}/other && echo b > {root}/other/b.txt && git -C {root}/other add . && git -C {root}/other commit -q -m b && git -C {root}/other push -q origin main && touch {root}/home/advanced"
    ));
    w.drive();
    w.assert_done();
    assert_eq!(w.ran("pull --no-rebase origin main"), 1, "{:#?}", w.log);
}

#[test]
fn a_program_answers_for_its_next_child_and_closes_after_the_last() {
    let w = World::new(false);
    let child = |slug: &str, status: &str, needs: &str| {
        let text = SP
            .replace(SLUG, slug)
            .replace("status: TODO", &format!("status: {status}"))
            .replace(
                "modo: auto\n",
                &format!("modo: auto\nparent: demo-program-2026-12-22\ndepends_on: [{needs}]\n"),
            );
        for old in ["TODO", "Done"] {
            let _ = fs::remove_file(w.path(&format!("sps/demo/{old}/{slug}.md")));
        }
        write(&w.path(&format!("sps/demo/{status}/{slug}.md")), &text);
    };
    let (first, second) = ("demo-first-2026-12-22", "demo-second-2026-12-22");
    write(
        &w.path("sps/demo/Doing/demo-program-2026-12-22.md"),
        &SP.replace(SLUG, "demo-program-2026-12-22")
            .replace("status: TODO", "status: Doing")
            .replace("modo: auto\n", &format!("modo: auto\nkind: program\nchildren:\n  - slug: {first}\n    depends_on: []\n  - slug: {second}\n    depends_on: [{first}]\n")),
    );
    let next = || -> Value {
        serde_json::from_str(&w.ok("kf next demo-program-2026-12-22 --json")).unwrap()
    };
    child(second, "TODO", first);
    child(first, "TODO", "");
    assert_eq!(next()["sp"], first);
    child(first, "Done", "");
    assert_eq!(next()["sp"], second);
    child(second, "Done", first);
    assert_eq!(next()["cmd"], "kf sp-fechar demo-program-2026-12-22");
}

fn new_rule_world() -> World {
    let w = World::new(false);
    let path = w.path(&format!("sps/demo/TODO/{SLUG}.md"));
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("date: 2026-12-22", "date: 2030-01-01")).unwrap();
    w
}

#[test]
fn kf_next_blocks_a_new_sp_as_soon_as_a_step_goes_missing() {
    let mut w = new_rule_world();
    let path = w.path(&format!("sps/demo/TODO/{SLUG}.md"));
    let text = fs::read_to_string(&path).unwrap();
    let cuts = "\n## Cortes\n- requisitos: a (dono: B)\n- eliminado: c\n- simplificado: d\n";
    fs::write(&path, text + cuts).unwrap();
    let ready = w.drive_until(|v| v["fase"] == "fazer");
    assert!(!ready.to_string().contains("- eliminado:"), "{ready}");
    let path = w.path(&format!("sps/demo/Doing/{SLUG}.md"));
    let text = fs::read_to_string(&path).unwrap();
    fs::write(&path, text.replace("- eliminado: c\n", "")).unwrap();
    let blocked = w.next();
    assert!(blocked.to_string().contains("- eliminado:"), "{blocked}");
}
