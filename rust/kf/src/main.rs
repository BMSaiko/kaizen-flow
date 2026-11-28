use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("version") => {
            println!("{}", kf_core::version_json());
            ExitCode::SUCCESS
        }
        Some(outro) => {
            eprintln!("kf: comando desconhecido: {outro}");
            ExitCode::from(2)
        }
        None => {
            eprintln!("uso: kf <version>");
            ExitCode::from(2)
        }
    }
}
