use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (out, err, rc) = kf_search::run(&args);
    print!("{out}");
    eprint!("{err}");
    ExitCode::from(rc as u8)
}
