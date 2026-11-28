use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("version") => {
            println!("{}", kf_core::version_json());
            ExitCode::SUCCESS
        }
        Some("context-budget") => {
            let (out, rc) = kf_core::context_budget::run(|k| std::env::var(k).ok());
            print!("{out}");
            ExitCode::from(rc as u8)
        }
        Some("da-stop") => {
            let (out, rc) = kf_core::da_stop::run(&args[1..]);
            print!("{out}");
            ExitCode::from(rc as u8)
        }
        Some(outro) => {
            eprintln!("kf: comando desconhecido: {outro}");
            ExitCode::from(2)
        }
        None => {
            eprintln!("uso: kf <version|context-budget|da-stop>");
            ExitCode::from(2)
        }
    }
}
