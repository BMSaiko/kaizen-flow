pub(crate) fn valor(args: &[String], flag: &str) -> Option<String> {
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

pub(crate) fn tem(args: &[String], flag: &str) -> bool {
    let igual = format!("{flag}=");
    args.iter().any(|a| a == flag || a.starts_with(&igual))
}

pub(crate) const FLAGS_COM_VALOR: &[&str] = &["--repo", "--days", "--map"];

pub(crate) fn posicionais(args: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a.starts_with("--") {
            if !a.contains('=') && FLAGS_COM_VALOR.contains(&a.as_str()) {
                i += 1;
            }
        } else {
            out.push(a.clone());
        }
        i += 1;
    }
    out
}

pub(crate) fn extrair_multi(args: &[String], flag: &str) -> (Vec<String>, Vec<String>) {
    let igual = format!("{flag}=");
    let mut valores = Vec::new();
    let mut resto = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == flag {
            i += 1;
            while i < args.len() && !args[i].starts_with("--") {
                valores.push(args[i].clone());
                i += 1;
            }
            continue;
        }
        if let Some(v) = a.strip_prefix(&igual) {
            valores.push(v.to_string());
        } else {
            resto.push(a.clone());
        }
        i += 1;
    }
    (valores, resto)
}

#[cfg(test)]
mod testes {
    use super::*;

    fn v(xs: &[&str]) -> Vec<String> {
        xs.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn boolean_flag_before_positional_keeps_it() {
        assert_eq!(posicionais(&v(&["--force", "slug"])), v(&["slug"]));
        assert_eq!(posicionais(&v(&["--yes", "slug"])), v(&["slug"]));
        assert_eq!(posicionais(&v(&["--json", "slug"])), v(&["slug"]));
    }

    #[test]
    fn value_flag_consumes_its_value() {
        assert_eq!(posicionais(&v(&["slug", "--repo", "/r"])), v(&["slug"]));
        assert_eq!(posicionais(&v(&["--repo", "/r", "slug"])), v(&["slug"]));
        assert_eq!(posicionais(&v(&["--days", "3", "slug"])), v(&["slug"]));
    }

    #[test]
    fn equals_form_and_mixture() {
        assert_eq!(posicionais(&v(&["--repo=/r", "slug"])), v(&["slug"]));
        assert_eq!(
            posicionais(&v(&["--force", "--repo", "/r", "slug", "--yes"])),
            v(&["slug"])
        );
    }

    #[test]
    fn extracts_every_value_until_next_flag() {
        let (vals, resto) = extrair_multi(
            &v(&["slug", "--map", "a", "b", "c", "--repo", "/r"]),
            "--map",
        );
        assert_eq!(vals, v(&["a", "b", "c"]));
        assert_eq!(resto, v(&["slug", "--repo", "/r"]));
    }

    #[test]
    fn keeps_quoted_single_value_and_equals_form() {
        let (vals, resto) = extrair_multi(&v(&["slug", "--map", "a b c"]), "--map");
        assert_eq!(vals, v(&["a b c"]));
        assert_eq!(resto, v(&["slug"]));
        let (vals, resto) = extrair_multi(&v(&["--map=a", "slug"]), "--map");
        assert_eq!(vals, v(&["a"]));
        assert_eq!(resto, v(&["slug"]));
    }

    #[test]
    fn absent_flag_leaves_args_untouched() {
        let (vals, resto) = extrair_multi(&v(&["slug", "--force"]), "--map");
        assert!(vals.is_empty());
        assert_eq!(resto, v(&["slug", "--force"]));
    }

    #[test]
    fn flag_without_values_yields_empty() {
        let (vals, resto) = extrair_multi(&v(&["slug", "--map"]), "--map");
        assert!(vals.is_empty());
        assert_eq!(resto, v(&["slug"]));
    }
}
