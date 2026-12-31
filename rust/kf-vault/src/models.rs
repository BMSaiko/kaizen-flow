use std::path::{Path, PathBuf};

use crate::json::{self, Json};

pub(crate) const MICHI_DEFAULT: &[(&str, &str)] = &[
    ("simples", "michi-leve"),
    ("default", "michi-exec"),
    ("complexo", "michi-complexo"),
];

pub(crate) type R<T> = Result<T, String>;

pub(crate) fn default_path() -> PathBuf {
    crate::root::vault_root()
        .join(".claude")
        .join("modelos.json")
}

fn truthy_str<'a>(j: &'a Json, k: &str) -> Option<&'a str> {
    j.get(k).and_then(Json::as_str).filter(|s| !s.is_empty())
}

fn pairs(j: &Json) -> &[(String, Json)] {
    match j {
        Json::Obj(p) => p,
        _ => &[],
    }
}

fn keys(j: Option<&Json>) -> Vec<String> {
    j.map(|v| pairs(v).iter().map(|(k, _)| k.clone()).collect())
        .unwrap_or_default()
}

pub(crate) fn load(path: &Path) -> R<Json> {
    let raw = match std::fs::read(path) {
        Ok(r) => r,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Err(format!("config não encontrada: {}", path.display()))
        }
        Err(e) => return Err(format!("config inválida ({}): {e}", path.display())),
    };
    let text =
        String::from_utf8(raw).map_err(|e| format!("config inválida ({}): {e}", path.display()))?;
    let data =
        json::parse(&text).map_err(|e| format!("config inválida ({}): {e}", path.display()))?;
    if !data.get("papeis").map(Json::e_obj).unwrap_or(false) {
        return Err(format!("config sem 'papeis': {}", path.display()));
    }
    Ok(data)
}

pub(crate) fn papel<'a>(data: &'a Json, nome: &str) -> R<&'a Json> {
    let p = data.get("papeis").and_then(|ps| ps.get(nome));
    match p {
        Some(p) if p.e_obj() && truthy_str(p, "model").is_some() => Ok(p),
        _ => Err(format!(
            "papel desconhecido: {nome} (há: {})",
            keys(data.get("papeis")).join(", ")
        )),
    }
}

fn michi_map(data: &Json) -> Vec<(String, String)> {
    let mut mapa: Vec<(String, String)> = MICHI_DEFAULT
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    for (k, v) in pairs(data.get("michi_modelo").unwrap_or(&Json::Null)) {
        let v = v.as_str().unwrap_or("").to_string();
        if let Some(e) = mapa.iter_mut().find(|(kk, _)| kk == k) {
            e.1 = v;
        } else {
            mapa.push((k.clone(), v));
        }
    }
    mapa
}

pub(crate) fn michi(data: &Json, nivel: &str) -> R<(String, String, Option<String>)> {
    let mapa = michi_map(data);
    let mut aviso = None;
    let mut nivel = nivel.to_string();
    if !mapa.iter().any(|(k, _)| *k == nivel) {
        let ks: Vec<&str> = mapa.iter().map(|(k, _)| k.as_str()).collect();
        aviso = Some(format!(
            "aviso: nível michi '{nivel}' desconhecido ({}); a usar default",
            ks.join(", ")
        ));
        nivel = "default".to_string();
    }
    let mut nome = mapa
        .iter()
        .find(|(k, _)| *k == nivel)
        .map(|(_, v)| v.clone())
        .unwrap_or_default();
    if data.get("papeis").and_then(|p| p.get(&nome)).is_none() {
        aviso = Some(
            "aviso: papel '".to_string() + &nome + "' em falta em modelos.json; a usar michi-exec",
        );
        nome = "michi-exec".to_string();
    }
    let p = papel(data, &nome)?;
    let effort = truthy_str(p, "effort").unwrap_or("low").to_string();
    Ok((
        truthy_str(p, "model").unwrap_or("").to_string(),
        effort,
        aviso,
    ))
}

pub(crate) fn local_alias(data: &Json, nome: &str) -> String {
    let locais = data.get("locais");
    let ativo = locais.and_then(|l| l.get("ativo")).and_then(Json::as_str);
    let perfil = ativo.and_then(|a| locais.and_then(|l| l.get("perfis")).and_then(|p| p.get(a)));
    match perfil {
        Some(p) if p.e_obj() => p
            .get(nome)
            .and_then(Json::as_str)
            .unwrap_or(nome)
            .to_string(),
        _ => nome.to_string(),
    }
}

pub(crate) fn pi_cmd(
    data: &Json,
    nome: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> R<Vec<String>> {
    let pi = data.get("pi").filter(|p| p.e_obj());
    let provider = env("KF_PI_PROVIDER").filter(|s| !s.is_empty()).or_else(|| {
        pi.and_then(|p| truthy_str(p, "provider"))
            .map(str::to_string)
    });
    let modelo = env("KF_PI_MODEL").filter(|s| !s.is_empty()).or_else(|| {
        pi.and_then(|p| p.get("papeis"))
            .and_then(|p| truthy_str(p, nome))
            .map(str::to_string)
    });
    let (Some(provider), Some(mut modelo)) = (provider, modelo) else {
        return Err(format!(
            "perfil do pi em falta para '{nome}': definir pi.provider e pi.papeis.{nome} em modelos.json ou KF_PI_PROVIDER/KF_PI_MODEL"
        ));
    };
    if provider == "basalt" {
        modelo = local_alias(data, &modelo);
    }
    Ok(vec![
        "pi".into(),
        "--provider".into(),
        provider,
        "--model".into(),
        modelo,
    ])
}
