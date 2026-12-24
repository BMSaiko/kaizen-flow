use serde_json::{json, Value};

use super::Res;

pub(super) fn linha(resultados: &[Res]) -> String {
    let mal: Vec<&Res> = resultados.iter().filter(|r| r.nivel != "ok").collect();
    if mal.is_empty() {
        return String::new();
    }
    let marca = if mal.iter().any(|r| r.nivel == "falha") {
        "falha"
    } else {
        "aviso"
    };
    let partes: Vec<String> = mal
        .iter()
        .map(|r| format!("{} {}", r.nome, r.resumo))
        .collect();
    format!(
        "health {marca}: {} → sb health --detalhe",
        partes.join(" · ")
    )
}

pub(super) fn json_res(resultados: &[Res]) -> String {
    let arr: Vec<Value> = resultados
        .iter()
        .map(|r| {
            json!({
                "nome": r.nome,
                "nivel": r.nivel,
                "resumo": r.resumo,
                "detalhe": r.detalhe,
                "corrigivel": r.corrigivel,
            })
        })
        .collect();
    format!(
        "{}\n",
        serde_json::to_string_pretty(&Value::Array(arr)).unwrap_or_default()
    )
}

pub(super) fn texto_res(resultados: &[Res], detalhe: bool) -> String {
    let mut saida = String::new();
    for r in resultados {
        saida.push_str(&format!("{:<5} {:<10} {}\n", r.nivel, r.nome, r.resumo));
        if detalhe {
            saida.push_str(
                &r.detalhe
                    .iter()
                    .map(|d| format!("      {d}"))
                    .collect::<Vec<String>>()
                    .join("\n"),
            );
            saida.push('\n');
        }
    }
    saida
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::health::res;

    #[test]
    fn linha_so_com_problemas() {
        let ok = res("a", "ok", "0", vec![], 0);
        assert_eq!(linha(std::slice::from_ref(&ok)), "");
        assert!(
            linha(&[ok, res("b", "aviso", "2 x", vec![], 0)]).starts_with("health aviso: b 2 x")
        );
        assert!(linha(&[res("c", "falha", "9", vec![], 0)]).starts_with("health falha:"));
    }
}
