#![cfg(test)]
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, SystemTime};

static LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

fn scratch(name: &str) -> PathBuf {
    let dir = kf_test::scratch(&format!("kf-command-guards-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn hook(command: &str, cwd: &Path) -> (String, i32) {
    let dir = scratch_log();
    std::env::set_var("KF_GUARD_LOG", dir.join("guard.log"));
    let event =
        serde_json::json!({"tool_name": "Bash", "cwd": cwd, "tool_input": {"command": command}});
    let (_, err, rc) = kf_guard::run(&[], event.to_string().as_bytes());
    (err, rc)
}

fn scratch_log() -> &'static Path {
    static DIR: OnceLock<PathBuf> = OnceLock::new();
    DIR.get_or_init(|| scratch("log"))
}

fn assert_blocked(cwd: &Path, hint: &str, commands: &[&str]) {
    for command in commands {
        let (err, rc) = hook(command, cwd);
        assert_eq!(rc, 2, "{command}");
        assert!(err.contains(hint), "{command}: {err}");
    }
}

fn assert_passes(cwd: &Path, commands: &[&str]) {
    for command in commands {
        let (err, rc) = hook(command, cwd);
        assert_eq!(rc, 0, "{command}: {err}");
    }
}

#[test]
fn stash_and_hard_reset_are_blocked() {
    let _g = lock();
    let dir = scratch("git");
    assert_blocked(
        &dir,
        "commit WIP",
        &[
            "git stash",
            "git stash push -m x",
            "git -C /tmp/x stash pop",
            "cd /tmp && git stash -u",
            "echo a\ngit stash drop",
        ],
    );
    assert_blocked(
        &dir,
        "git reset --keep",
        &["git reset --hard", "git reset -q --hard HEAD~1"],
    );
    assert_passes(
        &dir,
        &[
            "git stash list",
            "git stash show -p",
            "git reset --soft HEAD~1",
            "git reset HEAD file",
            "git log --grep stash",
            "echo 'git stash'",
            "git commit -m 'never git reset --hard'",
        ],
    );
}

#[test]
fn dotenv_reads_stay_blocked() {
    let _g = lock();
    let dir = scratch("env");
    assert_blocked(&dir, "segredos", &["cat .env", "head app/.env.local"]);
}

#[test]
fn watching_pr_checks_is_blocked() {
    let _g = lock();
    let dir = scratch("gh");
    assert_blocked(
        &dir,
        "kf ci-watch",
        &["gh pr checks 1 --watch", "gh pr checks --watch -R a/b 12"],
    );
    assert_passes(&dir, &["gh pr checks 1", "gh run watch 5", "kf ci-watch 1"]);
}

fn set_age(path: &Path, hours: u64) {
    let file = std::fs::File::options().write(true).open(path).unwrap();
    file.set_modified(SystemTime::now() - Duration::from_secs(hours * 3600))
        .unwrap();
}

const MIGRATIONS: [&str; 7] = [
    "supabase db push",
    "npx supabase db push --linked --yes",
    "npx prisma migrate deploy",
    "pnpm prisma migrate dev",
    "sqlx migrate run",
    "diesel migration run",
    "psql \"$DATABASE_URL\" -f change.sql",
];

#[test]
fn migrations_need_a_fresh_backup() {
    let _g = lock();
    let repo = scratch("migration");
    std::fs::write(repo.join("change.sql"), "ALTER TABLE a ADD b int;\n").unwrap();
    std::fs::write(repo.join("read.sql"), "SELECT 1;\n").unwrap();

    assert_blocked(&repo, "migrationBackup", &MIGRATIONS);

    std::fs::write(
        repo.join("kaizen.config.json"),
        r#"{"migrationBackup":{"path":"backups","command":"node backup.mjs tag"}}"#,
    )
    .unwrap();
    assert_blocked(&repo, "node backup.mjs tag", &MIGRATIONS);

    std::fs::create_dir(repo.join("backups")).unwrap();
    assert_blocked(&repo, "node backup.mjs tag", &["supabase db push"]);

    std::fs::create_dir(repo.join("backups/20270102-0000-pre")).unwrap();
    std::fs::write(repo.join("backups/20270102-0000-pre/schema.sql"), "").unwrap();
    assert_blocked(&repo, "node backup.mjs tag", &["supabase db push"]);

    let dump = repo.join("backups/dump.sql");
    std::fs::write(&dump, "x").unwrap();
    set_age(&dump, 25);
    assert_blocked(&repo, "node backup.mjs tag", &MIGRATIONS);

    set_age(&dump, 1);
    assert_passes(&repo, &MIGRATIONS);

    set_age(&dump, 3);
    std::fs::write(
        repo.join("kaizen.config.json"),
        r#"{"migrationBackup":{"path":"backups/dump.sql","command":"node backup.mjs tag","maxAgeHours":2,"commands":["rake db:migrate"]}}"#,
    )
    .unwrap();
    assert_blocked(&repo, "node backup.mjs tag", &["rake db:migrate"]);

    assert_passes(
        &repo,
        &[
            "supabase db push --dry-run",
            "supabase db push --local",
            "npx prisma migrate status",
            "psql -f read.sql",
            "psql -c 'select 1'",
            "rg 'prisma migrate' docs",
        ],
    );
}

#[test]
fn find_and_grep_are_blocked_inside_a_vault_only() {
    let _g = lock();
    let root = scratch("vault");
    let vault = root.join("vault");
    let repo = root.join("repo");
    std::fs::create_dir_all(vault.join("knowledge/infra")).unwrap();
    std::fs::write(vault.join("AGENTS.md"), "x").unwrap();
    std::fs::create_dir_all(repo.join("src")).unwrap();
    let outside = format!("grep -rn x {}", repo.display());
    let inside = format!("grep -rn x {}", vault.join("knowledge").display());

    assert_blocked(
        &vault,
        "rg",
        &[
            "find . -name a",
            "grep -rn x knowledge",
            "grep -r x",
            "grep -rn x . 2>/dev/null",
            "grep -rn x knowledge > /tmp/out",
            "find -name a",
            "grep -e x AGENTS.md",
            "grep -rn x -- knowledge",
            "cd knowledge && find infra",
            "echo a && grep x AGENTS.md",
            "timeout 10 find knowledge",
        ],
    );
    assert_blocked(&repo, "fd", &[inside.as_str()]);
    assert_passes(
        &vault,
        &[
            "rg x knowledge",
            "fd md knowledge",
            "git grep x",
            "cat AGENTS.md | grep x",
            "ls |& grep x",
            "grep x <<< abc",
            "find /etc -maxdepth 1",
            outside.as_str(),
            "grep -n '^>>>>' /etc/hostname",
            "grep -n 'a<b' /etc/hostname 2>/dev/null",
            "find /etc -maxdepth 2 -name AGENTS.md",
            "grep -n AGENTS.md /etc/hostname",
            "grep -n -e x -m 1 /etc/hostname",
            "grep -n x $UNKNOWN",
            "for f in a; do grep -c . \"$f\"; done",
            "grep -n x /nonexistent/gone/file.rs",
            "W=/nonexistent/wt; grep -rn x $W/rust",
        ],
    );
    assert_passes(&repo, &["find . -name a", "grep -rn x src"]);
}

#[test]
fn shadow_rules_log_without_blocking_and_keep_other_rules_enforced() {
    let _g = lock();
    let dir = scratch("shadow");
    std::env::set_var("KF_GUARD_SHADOW_RULES", "git-stash,pr-watch");
    assert_passes(&dir, &["git stash", "gh pr checks 1 --watch"]);
    assert_blocked(&dir, "git reset --keep", &["git reset --hard"]);
    assert_blocked(&dir, "segredos", &["cat .env"]);
    std::env::remove_var("KF_GUARD_SHADOW_RULES");
    let log = std::fs::read_to_string(scratch_log().join("guard.log")).unwrap();
    assert!(log.contains("shadow Bash git-stash"));
}

#[test]
fn agent_attribution_is_blocked_in_commits_and_prs() {
    let _g = lock();
    let dir = scratch("attribution");
    assert_blocked(
        &dir,
        "agent attribution",
        &[
            "git commit -m \"fix: x\n\nClaude-Session: https://claude.ai/code/session_1\"",
            "git -C /tmp/x commit -m 'fix: x' -m 'Co-Authored-By: bot <b@x>'",
            "git commit -F - <<'EOF'\nfix: x\n\nClaude-Session: https://claude.ai/code/session_1\nEOF",
            "gh pr create --title t --body 'Generated with [Claude Code]'",
        ],
    );
    assert_passes(
        &dir,
        &[
            "git commit -m 'feat: block the Claude-Session: trailer'",
            "git log --grep 'Claude-Session:'",
            "rg 'Co-Authored-By:' .",
        ],
    );
}

#[test]
fn gates_piped_into_tail_or_head_are_blocked() {
    let _g = lock();
    let dir = scratch("piped-gate");
    assert_blocked(
        &dir,
        "pipefail",
        &[
            "cargo test | tail -5",
            "cargo clippy --all-targets -- -D warnings 2>&1 | tail -20 && git commit -m x",
            "cargo +nightly nextest run |& head -40",
            "cd rust && timeout 600 cargo test 2>&1 | grep FAIL | tail -3",
            "npm run test:e2e | tail",
            "pnpm exec playwright test | head",
            "npx tsc --noEmit | head -30",
            "python -m pytest -q | tail -1",
            "gh pr checks 12 | tail -4",
            "kf gate --full | tail",
        ],
    );
    assert_passes(
        &dir,
        &[
            "set -o pipefail; cargo test | tail -5",
            "cargo test | tail -5; echo ${PIPESTATUS[0]}",
            "cargo test > out.log 2>&1; tail -5 out.log",
            "cargo test && git log | head",
            "git log --oneline | head -5",
            "cargo --version | head -1",
            "echo 'cargo test | tail'",
        ],
    );
}
