use crate::root::vault_root;

pub fn run(args: &[String]) -> u8 {
    let raiz = vault_root();
    let destino = kf_disco::estado_dir(&raiz);
    if args.iter().any(|a| a == "--dry-run") {
        println!(
            "dry-run: {} -> {}",
            raiz.join(".kaizen/estado").display(),
            destino.display()
        );
        return 0;
    }
    match kf_disco::migrar_estado(&raiz) {
        Ok(m) => {
            println!(
                "copied {} unchanged {} conflicts {} -> {}",
                m.copiados,
                m.ja_iguais,
                m.conflitos.len(),
                destino.display()
            );
            for c in &m.conflitos {
                eprintln!("conflict: {c}");
            }
            if m.conflitos.is_empty() {
                0
            } else {
                1
            }
        }
        Err(e) => {
            eprintln!("kf estado-migrar: {e}");
            2
        }
    }
}
