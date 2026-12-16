//! Liga o vault ao clone do kaizen-flow: symlinks por ficheiro e render dos marcadores `{{chave}}`.
//! Porte de `core/scripts/kf_link` (`--check` / `--apply`); nunca apaga nem pisa um ficheiro editado no vault.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const ESTADO: &str = ".kf-link.json";
const LEGADO: &str = ".kaizen-sync.json";
/// Scripts portados para o `kf` que ficam só no core (shim/fallback/paridade): o vault não os liga
const PORTADO: &str = "scripts/python_portado.txt";
/// pasta do core -> pasta no vault
const PASTAS: [(&str, &str); 4] = [
    ("scripts", "scripts"),
    ("commands", ".claude/commands"),
    ("skills", ".claude/skills"),
    ("pi", "pi"),
];
const IGNORAR: [&str; 5] = [
    "__pycache__",
    ".hypothesis",
    ".pytest_cache",
    ".ruff_cache",
    ".mypy_cache",
];
const FICHEIROS: [&str; 1] = [".claude/modelos.json"];
#[derive(Clone, Copy, PartialEq)]
pub enum Tipo {
    Link,
    Render,
}

pub struct Item {
    pub rel: String,
    pub origem: PathBuf,
    pub tipo: Tipo,
}

#[derive(Default)]
pub struct Resultado {
    pub divergentes: Vec<String>,
    pub alterados: Vec<String>,
}

fn sha(b: &[u8]) -> String {
    Sha256::digest(b)
        .iter()
        .map(|x| format!("{x:02x}"))
        .collect()
}

fn ignorado(p: &Path) -> bool {
    p.components()
        .any(|c| IGNORAR.iter().any(|i| c.as_os_str() == *i))
        || p.extension().is_some_and(|e| e == "pyc")
}

fn ficheiros(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            ficheiros(&p, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

/// Nomes em `core/scripts/` que o vault não liga (ver `core/scripts/python_portado.txt`).
fn portados(core: &Path) -> BTreeSet<String> {
    fs::read_to_string(core.join(PORTADO))
        .unwrap_or_default()
        .lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|l| l.replace('\\', "/"))
        .collect()
}

pub fn plano(core: &Path) -> Vec<Item> {
    let mut itens = Vec::new();
    for (pasta, destino) in PASTAS {
        let base = core.join(pasta);
        let mut fs_ = Vec::new();
        ficheiros(&base, &mut fs_);
        fs_.sort();
        for f in fs_.into_iter().filter(|f| !ignorado(f)) {
            let rel = f
                .strip_prefix(&base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            itens.push(Item {
                rel: format!("{destino}/{rel}"),
                origem: f,
                tipo: Tipo::Link,
            });
        }
    }
    for rel in FICHEIROS {
        if core.join(rel).is_file() {
            itens.push(Item {
                rel: rel.to_string(),
                origem: core.join(rel),
                tipo: Tipo::Link,
            });
        }
    }
    let fora = portados(core);
    itens.retain(|i| match i.rel.strip_prefix("scripts/") {
        Some(nome) => !fora.contains(nome),
        None => true,
    });
    for i in itens.iter_mut() {
        if fs::read(&i.origem)
            .map(|b| kf_ligados::has_marker(&b))
            .unwrap_or(false)
        {
            i.tipo = Tipo::Render;
        }
    }
    itens
}

fn json_map(p: &Path) -> BTreeMap<String, String> {
    let Ok(t) = fs::read_to_string(p) else {
        return BTreeMap::new();
    };
    match serde_json::from_str::<Value>(&t) {
        Ok(Value::Object(m)) => m
            .into_iter()
            .filter_map(|(k, v)| v.as_str().map(|s| (k, s.to_string())))
            .collect(),
        _ => BTreeMap::new(),
    }
}

fn mesmo(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// ok | ausente | desatualizado (seguro de refazer) | divergente (editado no vault)
fn avaliar(
    i: &Item,
    vault: &Path,
    cfg: &Value,
    conhecidos: &BTreeMap<String, String>,
) -> &'static str {
    let d = vault.join(&i.rel);
    let link = d
        .symlink_metadata()
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    let origem = fs::read(&i.origem).unwrap_or_default();
    if i.tipo == Tipo::Link {
        if link {
            return if mesmo(&d, &i.origem) {
                "ok"
            } else {
                "divergente"
            };
        }
        if !d.exists() {
            return "ausente";
        }
        let h = sha(&fs::read(&d).unwrap_or_default());
        return if h == sha(&origem) || conhecidos.get(&i.rel) == Some(&h) {
            "desatualizado"
        } else {
            "divergente"
        };
    }
    if link {
        return "divergente";
    }
    if !d.exists() {
        return "ausente";
    }
    let atual = fs::read(&d).unwrap_or_default();
    if atual == kf_ligados::render(&origem, cfg) {
        return "ok";
    }
    if conhecidos.get(&i.rel) == Some(&sha(&atual)) {
        "desatualizado"
    } else {
        "divergente"
    }
}

fn contexto(core: &Path, vault: &Path) -> (Value, BTreeMap<String, String>, Vec<Item>) {
    let mut conhecidos = json_map(&vault.join(LEGADO));
    conhecidos.extend(json_map(&vault.join(ESTADO)));
    (kf_ligados::config(vault), conhecidos, plano(core))
}

/// Symlinks para o core que já não apontam para nada nem estão no plano.
fn orfaos(vault: &Path, itens: &[Item], core: &Path) -> Vec<String> {
    let core = fs::canonicalize(core).unwrap_or_else(|_| core.to_path_buf());
    let mut out = Vec::new();
    for (_, destino) in PASTAS {
        let base = vault.join(destino);
        let mut todos = Vec::new();
        listar_links(&base, &mut todos);
        todos.sort();
        for f in todos {
            let rel = f
                .strip_prefix(vault)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let alvo = fs::read_link(&f).map(|t| {
                if t.is_absolute() {
                    t
                } else {
                    f.parent().unwrap().join(t)
                }
            });
            if alvo.is_ok_and(|a| a.starts_with(&core))
                && !itens.iter().any(|i| i.rel == rel)
                && !f.exists()
                && !out.contains(&rel)
            {
                out.push(rel);
            }
        }
    }
    out
}

fn listar_links(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let m = p.symlink_metadata();
        if m.as_ref().is_ok_and(|m| m.file_type().is_symlink()) {
            out.push(p);
        } else if p.is_dir() {
            listar_links(&p, out);
        }
    }
}

/// Só o que não está ok, na ordem do plano: (caminho, ausente|desatualizado|divergente|orfao).
pub fn estado(core: &Path, vault: &Path) -> Vec<(String, &'static str)> {
    let (cfg, conhecidos, itens) = contexto(core, vault);
    let mut out: Vec<_> = itens
        .iter()
        .filter_map(|i| {
            Some((i.rel.clone(), avaliar(i, vault, &cfg, &conhecidos))).filter(|(_, e)| *e != "ok")
        })
        .collect();
    out.extend(
        orfaos(vault, &itens, core)
            .into_iter()
            .map(|o| (o, "orfao")),
    );
    out
}

#[cfg(unix)]
fn ligar_fs(o: &Path, d: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(o, d)
}
#[cfg(windows)]
fn ligar_fs(o: &Path, d: &Path) -> std::io::Result<()> {
    std::os::windows::fs::symlink_file(o, d)
}

/// Liga/renderiza o que está ausente ou desatualizado; devolve os divergentes sem lhes tocar.
pub fn aplicar(core: &Path, vault: &Path) -> std::io::Result<Resultado> {
    let (cfg, conhecidos, itens) = contexto(core, vault);
    let mut r = Resultado::default();
    let antes = json_map(&vault.join(ESTADO));
    let mut novos = antes.clone();
    for i in &itens {
        let e = avaliar(i, vault, &cfg, &conhecidos);
        let d = vault.join(&i.rel);
        if e == "divergente" {
            r.divergentes.push(i.rel.clone());
            continue;
        }
        if e == "ok" {
            if i.tipo == Tipo::Render {
                novos.insert(i.rel.clone(), sha(&fs::read(&d)?));
            }
            continue;
        }
        if let Some(p) = d.parent() {
            fs::create_dir_all(p)?;
        }
        if i.tipo == Tipo::Link {
            if d.symlink_metadata().is_ok() {
                fs::remove_file(&d)?;
            }
            ligar_fs(&fs::canonicalize(&i.origem)?, &d)?;
        } else {
            fs::write(&d, kf_ligados::render(&fs::read(&i.origem)?, &cfg))?;
            novos.insert(i.rel.clone(), sha(&fs::read(&d)?));
        }
        r.alterados.push(i.rel.clone());
    }
    for o in orfaos(vault, &itens, core) {
        fs::remove_file(vault.join(&o))?;
        r.alterados.push(o);
    }
    if novos != antes {
        let mut t = serde_json::to_string_pretty(&novos).unwrap();
        t.push('\n');
        fs::write(vault.join(ESTADO), t)?;
    }
    Ok(r)
}

fn raiz_do_cwd() -> PathBuf {
    let cwd = std::env::current_dir().unwrap_or_default();
    std::process::Command::new("git")
        .arg("-C")
        .arg(&cwd)
        .args(["rev-parse", "--show-toplevel"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| PathBuf::from(String::from_utf8_lossy(&o.stdout).trim()))
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(cwd)
}

/// `kf link --check|--apply [--core DIR] [--vault DIR]` -> (stdout, stderr, rc)
pub fn run(args: &[String]) -> (String, String, i32) {
    let (mut check, mut apply, mut core, mut vault) = (false, false, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--check" => check = true,
            "--apply" => apply = true,
            "--core" => core = it.next().map(PathBuf::from),
            "--vault" => vault = it.next().map(PathBuf::from),
            _ => {
                return (
                    String::new(),
                    format!("kf link: argumento inválido: {a}\n"),
                    2,
                )
            }
        }
    }
    if check == apply {
        return (
            String::new(),
            "kf link: usar --check ou --apply (exclusivos)\n".into(),
            2,
        );
    }
    let core = core.unwrap_or_else(|| kf_ligados::package().join("core"));
    let vault = vault.unwrap_or_else(raiz_do_cwd);
    if !core.is_dir() {
        return (
            String::new(),
            format!("kf_link: core não existe: {}\n", core.display()),
            2,
        );
    }
    if check {
        let pend = estado(&core, &vault);
        let out: String = pend.iter().map(|(k, v)| format!("{v}: {k}\n")).collect();
        return (out, String::new(), i32::from(!pend.is_empty()));
    }
    match aplicar(&core, &vault) {
        Ok(r) => {
            let mut out = format!("alterados: {}\n", r.alterados.len());
            for k in &r.divergentes {
                out += &format!("divergente (editado no vault; levar para o clone): {k}\n");
            }
            (out, String::new(), i32::from(!r.divergentes.is_empty()))
        }
        Err(e) => (String::new(), format!("kf_link: {e}\n"), 2),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn escreve(p: &Path, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    #[test]
    fn render_uma_passagem_com_defeitos() {
        let cfg: Value =
            serde_json::from_str(r#"{"userName":"Ana","agentName":"{{userName}}"}"#).unwrap();
        let o = kf_ligados::render(b"{{userName}} {{agentName}} {{agentSlug}} {{outro}}", &cfg);
        assert_eq!(
            String::from_utf8(o).unwrap(),
            "Ana {{userName}} kaizen {{outro}}"
        );
    }

    #[test]
    fn plano_salta_os_portados_para_o_kf() {
        let t = tempfile::tempdir().unwrap();
        let core = t.path().join("core");
        escreve(
            &core.join(PORTADO),
            "# comentário\nda-stop.txt\n\ntest_da_stop.txt\n",
        );
        escreve(&core.join("scripts/da-stop.txt"), "x");
        escreve(&core.join("scripts/test_da_stop.txt"), "x");
        escreve(&core.join("scripts/handoff.txt"), "y");
        let rels: Vec<String> = plano(&core).iter().map(|i| i.rel.clone()).collect();
        assert!(rels.contains(&"scripts/handoff.txt".to_string()));
        assert!(!rels.contains(&"scripts/da-stop.txt".to_string()));
        assert!(!rels.contains(&"scripts/test_da_stop.txt".to_string()));
    }

    #[test]
    fn check_e_aplicar_ignoram_os_portados() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = (t.path().join("core"), t.path().join("vault"));
        escreve(&core.join(PORTADO), "da-stop.txt\n");
        escreve(&core.join("scripts/da-stop.txt"), "x");
        escreve(&core.join("scripts/handoff.txt"), "y");
        assert!(estado(&core, &vault)
            .iter()
            .all(|(k, _)| k != "scripts/da-stop.txt"));
        aplicar(&core, &vault).unwrap();
        assert!(!vault.join("scripts/da-stop.txt").exists());
        assert!(vault.join("scripts/handoff.txt").is_symlink());
    }

    #[test]
    fn aplicar_liga_renderiza_e_poupa_divergentes() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = (t.path().join("core"), t.path().join("vault"));
        escreve(&core.join("scripts/a.txt"), "a");
        escreve(&core.join("commands/c.md"), "olá {{userName}}");
        escreve(&core.join("scripts/__pycache__/x.pyc"), "x");
        escreve(&vault.join("kaizen.config.json"), r#"{"userName":"Ana"}"#);
        escreve(&vault.join("scripts/a.txt"), "editado");
        let r = aplicar(&core, &vault).unwrap();
        assert_eq!(r.divergentes, vec!["scripts/a.txt"]);
        assert_eq!(
            fs::read_to_string(vault.join(".claude/commands/c.md")).unwrap(),
            "olá Ana"
        );
        assert!(!vault.join("scripts/__pycache__").exists());
        assert_eq!(
            fs::read_to_string(vault.join("scripts/a.txt")).unwrap(),
            "editado"
        );
        fs::write(vault.join("scripts/a.txt"), "a").unwrap();
        assert_eq!(
            estado(&core, &vault),
            vec![("scripts/a.txt".to_string(), "desatualizado")]
        );
        aplicar(&core, &vault).unwrap();
        assert!(estado(&core, &vault).is_empty());
        assert!(vault
            .join("scripts/a.txt")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink());
    }
}

#[cfg(test)]
mod raiz_tests {
    use super::*;

    #[test]
    fn default_vault_is_the_git_toplevel_of_the_cwd() {
        let base = std::env::temp_dir().join(format!("kf-link-root-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("sub")).unwrap();
        std::process::Command::new("git")
            .arg("init")
            .arg("-q")
            .arg(&base)
            .status()
            .unwrap();
        let antes = std::env::current_dir().unwrap();
        std::env::set_current_dir(base.join("sub")).unwrap();
        let raiz = raiz_do_cwd();
        std::env::set_current_dir(antes).unwrap();
        assert_eq!(
            fs::canonicalize(raiz).unwrap(),
            fs::canonicalize(&base).unwrap()
        );
    }
}

#[cfg(test)]
mod characterization_tests {
    use super::*;

    fn put(p: &Path, t: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, t).unwrap();
    }

    fn full_vault(base: &Path) -> (PathBuf, PathBuf) {
        let core = base.join("pkg/core");
        put(&core.join("scripts/a.txt"), "A\n");
        put(&core.join("scripts/__pycache__/x.pyc"), "junk");
        put(
            &core.join("commands/sp.md"),
            "Hi {{userName}}, I am {{agentName}}\n",
        );
        put(&core.join("skills/michi/SKILL.md"), "michi\n");
        put(&core.join("pi/ext.ts"), "ext\n");
        put(&core.join(".claude/modelos.json"), "{}\n");
        put(&core.join("knowledge/projects/x.md"), "template\n");
        let vault = base.join("vault");
        put(&vault.join("scripts/so_vault.txt"), "V\n");
        put(
            &vault.join("kaizen.config.json"),
            r#"{"userName":"Ana","agentName":"Atlas"}"#,
        );
        (core, vault)
    }

    fn args(core: &Path, vault: &Path, flag: &str) -> Vec<String> {
        vec![
            flag.to_string(),
            "--core".to_string(),
            core.to_string_lossy().into_owned(),
            "--vault".to_string(),
            vault.to_string_lossy().into_owned(),
        ]
    }

    fn is_link(p: &Path) -> bool {
        p.symlink_metadata()
            .map(|m| m.file_type().is_symlink())
            .unwrap_or(false)
    }

    #[test]
    fn plan_classifies_link_render_and_skips_the_rest() {
        let t = tempfile::tempdir().unwrap();
        let (core, _) = full_vault(t.path());
        let items = plan_map(&core);
        assert!(items["scripts/a.txt"] == Tipo::Link);
        assert!(items[".claude/commands/sp.md"] == Tipo::Render);
        assert!(items[".claude/skills/michi/SKILL.md"] == Tipo::Link);
        assert!(items["pi/ext.ts"] == Tipo::Link);
        assert!(items[".claude/modelos.json"] == Tipo::Link);
        assert!(!items.keys().any(|r| r.contains("pycache")
            || r.starts_with("knowledge/")
            || r.contains("so_vault")));
    }

    fn plan_map(core: &Path) -> BTreeMap<String, Tipo> {
        plano(core).into_iter().map(|i| (i.rel, i.tipo)).collect()
    }

    #[test]
    fn plan_ignores_test_caches() {
        let t = tempfile::tempdir().unwrap();
        let (core, _) = full_vault(t.path());
        for d in [
            "scripts/.hypothesis/constants",
            "scripts/.pytest_cache/v",
            "scripts/.ruff_cache",
        ] {
            put(&core.join(d).join("x"), "c");
        }
        assert!(!plan_map(&core).keys().any(|r| {
            r.contains(".hypothesis") || r.contains(".pytest_cache") || r.contains(".ruff_cache")
        }));
    }

    #[test]
    fn apply_links_renders_and_keeps_vault_only_files() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = full_vault(t.path());
        let r = aplicar(&core, &vault).unwrap();
        assert!(r.divergentes.is_empty());
        assert!(is_link(&vault.join("scripts/a.txt")));
        let sp = vault.join(".claude/commands/sp.md");
        assert!(!is_link(&sp));
        assert_eq!(fs::read_to_string(&sp).unwrap(), "Hi Ana, I am Atlas\n");
        assert_eq!(
            fs::read_to_string(vault.join("scripts/so_vault.txt")).unwrap(),
            "V\n"
        );
        assert!(estado(&core, &vault).is_empty());
    }

    #[test]
    fn apply_is_idempotent() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = full_vault(t.path());
        aplicar(&core, &vault).unwrap();
        let again = aplicar(&core, &vault).unwrap();
        assert!(again.alterados.is_empty() && again.divergentes.is_empty());
        assert!(estado(&core, &vault).is_empty());
    }

    #[test]
    fn render_regenerates_after_pull_but_never_overwrites_a_vault_edit() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = full_vault(t.path());
        aplicar(&core, &vault).unwrap();
        put(&core.join("commands/sp.md"), "v2 {{userName}}\n");
        assert_eq!(
            estado(&core, &vault),
            vec![(".claude/commands/sp.md".to_string(), "desatualizado")]
        );
        assert!(aplicar(&core, &vault).unwrap().divergentes.is_empty());
        let sp = vault.join(".claude/commands/sp.md");
        assert_eq!(fs::read_to_string(&sp).unwrap(), "v2 Ana\n");
        fs::write(&sp, "edited by hand\n").unwrap();
        put(&core.join("commands/sp.md"), "v3\n");
        assert_eq!(
            aplicar(&core, &vault).unwrap().divergentes,
            vec![".claude/commands/sp.md"]
        );
        assert_eq!(fs::read_to_string(&sp).unwrap(), "edited by hand\n");
    }

    #[test]
    fn identical_copy_becomes_a_link_and_a_divergent_one_stays() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = full_vault(t.path());
        put(&vault.join("scripts/a.txt"), "A\n");
        put(&vault.join(".claude/skills/michi/SKILL.md"), "changed\n");
        let r = aplicar(&core, &vault).unwrap();
        assert!(is_link(&vault.join("scripts/a.txt")));
        assert_eq!(r.divergentes, vec![".claude/skills/michi/SKILL.md"]);
    }

    #[test]
    fn divergent_file_is_reported_and_left_alone() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = full_vault(t.path());
        put(&vault.join("scripts/a.txt"), "edited in the vault\n");
        assert_eq!(
            estado(&core, &vault)
                .into_iter()
                .find(|(k, _)| k == "scripts/a.txt")
                .map(|(_, v)| v),
            Some("divergente")
        );
        aplicar(&core, &vault).unwrap();
        assert!(!is_link(&vault.join("scripts/a.txt")));
    }

    #[test]
    fn old_copy_from_the_legacy_manifest_is_replaced() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = full_vault(t.path());
        put(&vault.join("scripts/a.txt"), "A old\n");
        let h = sha(b"A old\n");
        put(
            &vault.join(LEGADO),
            &format!("{{\"scripts/a.txt\":\"{h}\"}}"),
        );
        assert!(aplicar(&core, &vault).unwrap().divergentes.is_empty());
        assert!(is_link(&vault.join("scripts/a.txt")));
    }

    #[test]
    fn orphan_link_is_removed() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = full_vault(t.path());
        aplicar(&core, &vault).unwrap();
        fs::remove_file(core.join("scripts/a.txt")).unwrap();
        assert_eq!(
            estado(&core, &vault),
            vec![("scripts/a.txt".to_string(), "orfao")]
        );
        aplicar(&core, &vault).unwrap();
        assert!(vault.join("scripts/a.txt").symlink_metadata().is_err());
    }

    #[test]
    fn render_replaced_by_a_symlink_is_divergent() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = full_vault(t.path());
        aplicar(&core, &vault).unwrap();
        let d = vault.join(".claude/commands/sp.md");
        fs::remove_file(&d).unwrap();
        ligar_fs(&core.join("commands/sp.md"), &d).unwrap();
        let state: BTreeMap<_, _> = estado(&core, &vault).into_iter().collect();
        assert_eq!(state[".claude/commands/sp.md"], "divergente");
    }

    #[test]
    fn cli_check_and_apply_return_the_expected_rc_and_output() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = full_vault(t.path());
        let (out, _, rc) = run(&args(&core, &vault, "--check"));
        assert_eq!(rc, 1);
        assert!(out.contains("ausente: scripts/a.txt"));
        let (out, _, rc) = run(&args(&core, &vault, "--apply"));
        assert_eq!(rc, 0);
        assert!(out.contains("alterados:"));
        assert_eq!(run(&args(&core, &vault, "--check")).2, 0);
    }

    #[test]
    fn cli_missing_core_returns_2() {
        let t = tempfile::tempdir().unwrap();
        let (_, vault) = full_vault(t.path());
        let missing = t.path().join("nope");
        assert_eq!(run(&args(&missing, &vault, "--check")).2, 2);
    }

    #[test]
    fn cli_apply_returns_1_with_a_divergent_file() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = full_vault(t.path());
        put(&vault.join(".claude/skills/michi/SKILL.md"), "changed\n");
        let (out, _, rc) = run(&args(&core, &vault, "--apply"));
        assert_eq!(rc, 1);
        assert!(out.contains("divergente (editado no vault"));
    }
}
