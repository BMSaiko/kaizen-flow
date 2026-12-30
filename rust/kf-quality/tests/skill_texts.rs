use regex::Regex;
use std::fs;
use std::path::{Path, PathBuf};

fn core() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../core")
}

fn skill(parts: &str) -> String {
    let path = core().join("skills").join(parts);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn assert_contains(text: &str, needles: &[&str]) {
    for needle in needles {
        assert!(text.contains(needle), "missing: {needle}");
    }
}

fn michi() -> String {
    skill("michi/SKILL.md")
}

fn cycle() -> String {
    skill("michi/references/michi-ciclo.md")
}

#[test]
fn definition_of_ready_blocks_and_skip_records_assumptions() {
    let text = skill("grill-me/SKILL.md");
    assert_contains(
        &text,
        &[
            "Definition of Ready",
            "gate executável",
            "o SP não passa ao DP",
            "skip grill",
            "Assunções",
        ],
    );
}

#[test]
fn spike_is_documented_and_linked() {
    assert_contains(
        &skill("michi/references/michi-spike.md"),
        &["spike: incerto", "max_requests", "GO", "NO-GO"],
    );
    assert_contains(&michi(), &["michi-ciclo.md"]);
    assert_contains(&cycle(), &["michi-spike.md"]);
    assert_contains(&skill("grill-me/SKILL.md"), &["michi-spike.md"]);
}

#[test]
fn walking_skeleton_is_in_the_plan_skill() {
    assert_contains(
        &skill("dp/SKILL.md"),
        &["walking skeleton", "plan-validate"],
    );
}

#[test]
fn michi_stays_under_six_kilobytes() {
    assert!(michi().len() <= 6 * 1024);
}

#[test]
fn every_phase_has_an_existing_skill_in_the_cycle_table() {
    let text = cycle();
    for phase in [
        "grill-me", "dp", "da", "auditar", "kf-ship", "reflect", "commit",
    ] {
        let pattern = format!(r"`/{}[ `]|`/commit-msg` → `/commit`", regex::escape(phase));
        assert!(
            Regex::new(&pattern).unwrap().is_match(&text),
            "phase {phase}"
        );
        let exists = phase == "commit"
            || core().join("skills").join(phase).is_dir()
            || core().join("commands").join(format!("{phase}.md")).exists();
        assert!(exists, "skill {phase}");
    }
}

#[test]
fn flow_order_is_described_once_and_skips_are_kept() {
    let both = michi() + &cycle();
    assert_eq!(both.matches("preparar → fazer → fechar").count(), 1);
    assert_contains(&cycle(), &["skip <fase>", "go to DA"]);
}

#[test]
fn michi_version_is_at_least_three() {
    let found = Regex::new(r"(?m)^version:\s*(\d+)")
        .unwrap()
        .captures(&michi())
        .unwrap()[1]
        .parse::<u32>()
        .unwrap();
    assert!(found >= 3);
}

#[test]
fn cited_references_exist() {
    let both = michi() + &cycle();
    for found in Regex::new(r"michi-[a-z-]+\.md").unwrap().find_iter(&both) {
        assert!(
            Path::new(&core().join("skills/michi/references").join(found.as_str())).exists(),
            "{}",
            found.as_str()
        );
    }
}

#[test]
fn long_rules_live_only_in_references() {
    let text = michi();
    for key in [
        "kaizen_hooks.py fire",
        "Limpar e iniciar o SP",
        "Se aparecer `[context-guard]",
        "enganei-me",
    ] {
        assert!(!text.contains(key), "duplicated: {key}");
    }
}

#[test]
fn michi_takes_and_releases_the_story_lock() {
    assert_contains(
        &skill("michi/references/michi-orquestracao.md"),
        &[
            "kf sp-resume <slug> --lock",
            "kf sp-resume <slug> --unlock",
            "EC-043",
        ],
    );
}

#[test]
fn programs_run_sequentially_and_only_ask_in_manual_mode() {
    assert_contains(
        &skill("michi/references/michi-orquestracao.md"),
        &[
            "sem `execucao:` = sequencial, sem perguntar",
            "kf sp-loop start --program <slug>",
            "kf sp-handoff --spawn",
            "em `modo: manual`, `kf perguntar` «Iniciar o programa?»",
        ],
    );
}

#[test]
fn reflect_routes_fixes_now_or_to_the_backlog() {
    let text = skill("reflect/SKILL.md").to_lowercase();
    assert_contains(
        &text,
        &[
            "crítico",
            "quickfix",
            "ambíguo",
            "aplicar já",
            "improvement-backlog",
        ],
    );
    let template = skill("reflect/references/reflect-template.md");
    assert_contains(
        &template.to_lowercase(),
        &["quickfix", "improvement-backlog"],
    );
    for body in [skill("reflect/SKILL.md"), template] {
        assert!(!body.contains("Apply which? (A/B/C/none)"));
    }
}

#[test]
fn analysis_filters_by_five_steps_and_hands_the_seed_to_super_prompt() {
    let text = skill("analise/SKILL.md");
    assert_contains(
        &text,
        &[
            "Só leitura",
            "## 4. Filtro",
            "1. Medir",
            "2. Questionar",
            "3. Apagar",
            "4. Simplificar",
            "5. Acelerar e automatizar",
            "Para decidir",
            "no máximo 4",
            "semente",
            "`/clear`",
            "`super-prompt`",
        ],
    );
    assert!(!text.contains("first-principles"));
}

#[test]
fn super_prompt_starts_at_grill_me_and_takes_the_analysis_seed() {
    let text = skill("super-prompt/SKILL.md");
    assert_contains(
        &text,
        &[
            "Semente da `analise`",
            "ronda 1",
            "que achados entram",
            "vira o gate do SP",
        ],
    );
    let sp = fs::read_to_string(core().join("commands/sp.md")).unwrap();
    for body in [
        text,
        skill("super-prompt/references/super-prompt-extra.md"),
        skill("super-prompt/references/super-prompt-pitfalls.md"),
        sp,
    ] {
        let lower = body.to_lowercase();
        assert!(!lower.contains("brainstorm"));
        assert!(!lower.contains("swot"));
    }
}

#[test]
fn brainstorm_is_standalone_only() {
    let text = skill("brainstorm/SKILL.md");
    assert!(!text.to_lowercase().contains("super-prompt"));
    assert!(!text.to_lowercase().contains("super prompt"));
    assert!(!text.contains("Encadeado"));
    assert!(!skill("michi/references/michi-help.md").contains("brainstorm"));
}
