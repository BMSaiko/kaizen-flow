//! `kf doc-move <dr|dp> <slug> <todo|doing|done>`: alias de `sp-move.py --tipo`.
//! Referência: `scripts/doc-move.py`.

use std::path::PathBuf;

use crate::cli;
use crate::cmd::doc_ops::{default_root, move_doc};

pub fn run(args: &[String]) -> u8 {
    let pos = cli::posicionais(args);
    if pos.len() < 3 {
        eprintln!("uso: kf doc-move <dr|dp> <slug> <todo|doing|done>");
        return 2;
    }
    let root = cli::valor(args, "--root")
        .map(PathBuf::from)
        .unwrap_or_else(default_root);
    match move_doc(&root, &pos[0].to_lowercase(), &pos[1], &pos[2]) {
        Ok(msg) => {
            println!("{msg}");
            0
        }
        Err(e) => {
            eprintln!("erro: {e}");
            1
        }
    }
}
