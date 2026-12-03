//! Liga o vault ao clone do kaizen-flow: symlinks por ficheiro e render dos marcadores `{{chave}}`.
//! Porte de `core/scripts/kf_link.py` (`--check` / `--apply`); nunca apaga nem pisa um ficheiro editado no vault.

use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const ESTADO: &str = ".kf-link.json";
const LEGADO: &str = ".kaizen-sync.json";
/// .py portados para o `kf` que ficam só no core (shim/fallback/paridade): o vault não os liga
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
const DEFEITOS: [(&str, &str); 4] = [
    ("userFullName", "the user"),
    ("userName", "user"),
    ("agentName", "the agent"),
    ("agentSlug", "kaizen"),
];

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

/// Procura `{{chave}}` em `b` a partir de `i`; devolve (fim, chave).
fn marcador(b: &[u8], i: usize) -> Option<(usize, &'static str)> {
    if !b[i..].starts_with(b"{{") {
        return None;
    }
    DEFEITOS.iter().find_map(|(k, _)| {
        let m = format!("{{{{{k}}}}}");
        b[i..]
            .starts_with(m.as_bytes())
            .then_some((i + m.len(), *k))
    })
}

fn tem_marcador(b: &[u8]) -> bool {
    (0..b.len()).any(|i| marcador(b, i).is_some())
}

fn valor(cfg: &Value, k: &str, defeito: &str) -> String {
    match cfg.get(k) {
        Some(Value::String(s)) if !s.is_empty() => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => defeito.to_string(),
    }
}

/// Uma só passagem (o valor de um marcador não é re-expandido).
pub fn render(dados: &[u8], cfg: &Value) -> Vec<u8> {
    let mut out = Vec::with_capacity(dados.len());
    let mut i = 0;
    while i < dados.len() {
        match marcador(dados, i) {
            Some((fim, k)) => {
                let d = DEFEITOS
                    .iter()
                    .find(|(c, _)| *c == k)
                    .map(|(_, d)| *d)
                    .unwrap_or("");
                out.extend_from_slice(valor(cfg, k, d).as_bytes());
                i = fim;
            }
            None => {
                out.push(dados[i]);
                i += 1;
            }
        }
    }
    out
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
            .map(|b| tem_marcador(&b))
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

fn config(vault: &Path) -> Value {
    fs::read_to_string(vault.join("kaizen.config.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v.is_object())
        .unwrap_or(Value::Object(Default::default()))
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
    if atual == render(&origem, cfg) {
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
    (config(vault), conhecidos, plano(core))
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
            fs::write(&d, render(&fs::read(&i.origem)?, &cfg))?;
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

fn pacote() -> PathBuf {
    match std::env::var("KAIZEN_FLOW_HOME") {
        Ok(v) if !v.is_empty() => PathBuf::from(v),
        _ => PathBuf::from(std::env::var("HOME").unwrap_or_default())
            .join("Documents")
            .join("code")
            .join("kaizen-flow"),
    }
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
    let core = core.unwrap_or_else(|| pacote().join("core"));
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
        let o = render(b"{{userName}} {{agentName}} {{agentSlug}} {{outro}}", &cfg);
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
            "# comentário\nda-stop.py\n\ntest_da_stop.py\n",
        );
        escreve(&core.join("scripts/da-stop.py"), "x");
        escreve(&core.join("scripts/test_da_stop.py"), "x");
        escreve(&core.join("scripts/handoff.py"), "y");
        let rels: Vec<String> = plano(&core).iter().map(|i| i.rel.clone()).collect();
        assert!(rels.contains(&"scripts/handoff.py".to_string()));
        assert!(!rels.contains(&"scripts/da-stop.py".to_string()));
        assert!(!rels.contains(&"scripts/test_da_stop.py".to_string()));
    }

    #[test]
    fn check_e_aplicar_ignoram_os_portados() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = (t.path().join("core"), t.path().join("vault"));
        escreve(&core.join(PORTADO), "da-stop.py\n");
        escreve(&core.join("scripts/da-stop.py"), "x");
        escreve(&core.join("scripts/handoff.py"), "y");
        assert!(estado(&core, &vault)
            .iter()
            .all(|(k, _)| k != "scripts/da-stop.py"));
        aplicar(&core, &vault).unwrap();
        assert!(!vault.join("scripts/da-stop.py").exists());
        assert!(vault.join("scripts/handoff.py").is_symlink());
    }

    #[test]
    fn aplicar_liga_renderiza_e_poupa_divergentes() {
        let t = tempfile::tempdir().unwrap();
        let (core, vault) = (t.path().join("core"), t.path().join("vault"));
        escreve(&core.join("scripts/a.py"), "a");
        escreve(&core.join("commands/c.md"), "olá {{userName}}");
        escreve(&core.join("scripts/__pycache__/x.pyc"), "x");
        escreve(&vault.join("kaizen.config.json"), r#"{"userName":"Ana"}"#);
        escreve(&vault.join("scripts/a.py"), "editado");
        let r = aplicar(&core, &vault).unwrap();
        assert_eq!(r.divergentes, vec!["scripts/a.py"]);
        assert_eq!(
            fs::read_to_string(vault.join(".claude/commands/c.md")).unwrap(),
            "olá Ana"
        );
        assert!(!vault.join("scripts/__pycache__").exists());
        assert_eq!(
            fs::read_to_string(vault.join("scripts/a.py")).unwrap(),
            "editado"
        );
        fs::write(vault.join("scripts/a.py"), "a").unwrap();
        assert_eq!(
            estado(&core, &vault),
            vec![("scripts/a.py".to_string(), "desatualizado")]
        );
        aplicar(&core, &vault).unwrap();
        assert!(estado(&core, &vault).is_empty());
        assert!(vault
            .join("scripts/a.py")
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
