//! Leitura de argv ao estilo `argparse` dos scripts Python (posicionais + `--flag valor` / `--flag=valor`).

/// Valor de `--flag` (nas duas formas); `None` se não aparece.
pub fn valor(args: &[String], flag: &str) -> Option<String> {
    let igual = format!("{flag}=");
    for (i, a) in args.iter().enumerate() {
        if a == flag {
            return args.get(i + 1).cloned();
        }
        if let Some(v) = a.strip_prefix(&igual) {
            return Some(v.to_string());
        }
    }
    None
}

/// `true` se `--flag` aparece (qualquer forma).
pub fn tem(args: &[String], flag: &str) -> bool {
    let igual = format!("{flag}=");
    args.iter().any(|a| a == flag || a.starts_with(&igual))
}

/// Posicionais: tudo o que não é `--flag` nem o valor imediatamente seguinte a um `--flag`.
pub fn posicionais(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a.starts_with("--") {
            if !a.contains('=') {
                i += 1; // o valor do flag
            }
        } else {
            out.push(a.clone());
        }
        i += 1;
    }
    out
}

/// `str.isdigit()` do Python (ASCII, como nos scripts).
pub fn e_inteiro(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
