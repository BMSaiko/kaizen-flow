use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use regex::Regex;

use super::{res, Res, R};

const SUBPROCESS_RE: &str = r"\bsubprocess\.(run|Popen|call|check_output|check_call)\b";
const SEM_TESTE_OK: [&str; 8] = [
    "android-scan.py",
    "check-readme-why-tokens.py",
    "check-why-tokens.py",
    "deploy-commit-hook.py",
    "fix-commit-author.py",
    "herdr-e2e-multiprojeto.py",
    "setup-git-author.py",
    "vault-reorg.py",
];

const SUBPROCESS_OK: [&str; 2] = ["painel_backend.py", "conftest.py"];

fn ler(p: &Path) -> String {
    fs::read(p)
        .map(|b| String::from_utf8_lossy(&b).into_owned())
        .unwrap_or_default()
}

fn nome(p: &Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

pub(super) struct ScriptsLidos {
    testes: Vec<(String, String)>,
    scripts: Vec<(PathBuf, String)>,
}

pub(super) fn scripts_lidos(raiz: &Path) -> ScriptsLidos {
    let dir = raiz.join("scripts");
    let mut out = ScriptsLidos {
        testes: Vec::new(),
        scripts: Vec::new(),
    };
    let Ok(rd) = fs::read_dir(&dir) else {
        return out;
    };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let Ok(tipo) = e.file_type() else { continue };
        let p = e.path();
        if !(tipo.is_file() || (tipo.is_symlink() && p.is_file())) || !n.ends_with(".py") {
            continue;
        }
        if n.starts_with("test_") {
            out.testes.push((n, ler(&p)));
        } else {
            let c = ler(&p);
            out.scripts.push((p, c));
        }
    }
    out.scripts.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

fn stem_py(p: &Path) -> String {
    p.file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .replace('-', "_")
}

fn escape_re(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if "-+.?*()[]{}|^$\\".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn refere(texto: &str, stem: &str) -> bool {
    let outro = stem.replace('_', "-");
    let alts = if outro != stem {
        format!("{}|{}", escape_re(stem), escape_re(&outro))
    } else {
        escape_re(stem)
    };
    let padrao = format!(r##"(?:\b(?:import|from)\s+(?:{alts})\b|["'/](?:{alts})\.py["'])"##);
    Regex::new(&padrao).is_ok_and(|re| re.is_match(texto))
}

pub(super) fn sem_teste(sd: &ScriptsLidos) -> R<Res> {
    let testes = &sd.testes;
    let conteudo: HashMap<&Path, &str> = sd
        .scripts
        .iter()
        .map(|(p, c)| (p.as_path(), c.as_str()))
        .collect();
    let scripts: Vec<&PathBuf> = sd
        .scripts
        .iter()
        .map(|(p, _)| p)
        .filter(|p| {
            let n = nome(p);
            !n.starts_with('_') && !SEM_TESTE_OK.contains(&n.as_str()) && n != "conftest.py"
        })
        .collect();
    let texto_testes: String = testes
        .iter()
        .map(|(_, c)| c.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let testados: HashSet<String> = scripts
        .iter()
        .filter(|p| {
            let st = stem_py(p);
            testes.iter().any(|(n, _)| *n == format!("test_{st}.py")) || refere(&texto_testes, &st)
        })
        .map(|p| nome(p))
        .collect();
    let texto_testados: String = scripts
        .iter()
        .filter(|p| testados.contains(&nome(p)))
        .map(|p| conteudo[p.as_path()])
        .collect::<Vec<_>>()
        .join("\n");
    let lista: Vec<String> = scripts
        .iter()
        .filter(|p| !testados.contains(&nome(p)) && !refere(&texto_testados, &stem_py(p)))
        .map(|p| nome(p))
        .collect();
    if lista.is_empty() {
        Ok(res("sem-teste", "ok", "0 scripts", vec![], 0))
    } else {
        Ok(res(
            "sem-teste",
            "aviso",
            &format!("{} scripts", lista.len()),
            lista.into_iter().take(30).collect(),
            0,
        ))
    }
}

pub(super) fn subprocess_direto(sd: &ScriptsLidos) -> R<Res> {
    let Ok(re) = Regex::new(SUBPROCESS_RE) else {
        return Ok(res("subprocess", "ok", "0 scripts", vec![], 0));
    };
    let mut lista = Vec::new();
    for (p, texto) in &sd.scripts {
        let n = nome(p);
        if SUBPROCESS_OK.contains(&n.as_str()) {
            continue;
        }
        let contagem = re.find_iter(texto).count();
        if contagem > 0 {
            lista.push(format!("{n}: {contagem}"));
        }
    }
    if lista.is_empty() {
        Ok(res("subprocess", "ok", "0 scripts", vec![], 0))
    } else {
        Ok(res(
            "subprocess",
            "aviso",
            &format!("{} scripts com subprocess direto", lista.len()),
            lista.into_iter().take(30).collect(),
            0,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::health::testutil::*;

    #[test]
    fn sem_teste_e_subprocess() {
        let v = vault();
        let s = v.path().join("scripts");
        fs::write(s.join("tem-teste.py"), "x = 1\n").unwrap();
        fs::write(s.join("test_tem_teste.py"), "").unwrap();
        fs::write(
            s.join("sem.py"),
            "import subprocess\nsubprocess.run(['x'])\n",
        )
        .unwrap();
        fs::write(
            s.join("painel_backend.py"),
            "import subprocess\nsubprocess.run(['x'])\n",
        )
        .unwrap();
        let sd = scripts_lidos(v.path());
        assert_eq!(
            sem_teste(&sd).unwrap().detalhe,
            vec!["painel_backend.py".to_string(), "sem.py".to_string()]
        );
        let r = subprocess_direto(&sd).unwrap();
        assert_eq!(r.detalhe, vec!["sem.py: 1".to_string()]);
    }

    #[test]
    fn sem_teste_conta_cobertura_indireta() {
        let v = vault();
        let s = v.path().join("scripts");
        fs::write(s.join("fachada.py"), "import base_mod\n").unwrap();
        fs::write(s.join("base_mod.py"), "x = 1\n").unwrap();
        fs::write(s.join("sp-cli.py"), "x = 1\n").unwrap();
        fs::write(s.join("orfao.py"), "x = 1\n").unwrap();
        fs::write(s.join("orfao_extra.py"), "x = 1\n").unwrap();
        fs::write(s.join("vault-reorg.py"), "x = 1\n").unwrap();
        fs::write(s.join("test_fachada.py"), "").unwrap();
        fs::write(
            s.join("test_outro.py"),
            "carregar(HERE / 'sp-cli.py')\nimport orfao_extra_x\n",
        )
        .unwrap();
        assert_eq!(
            sem_teste(&scripts_lidos(v.path())).unwrap().detalhe,
            vec!["orfao.py".to_string(), "orfao_extra.py".to_string()]
        );
    }
}
