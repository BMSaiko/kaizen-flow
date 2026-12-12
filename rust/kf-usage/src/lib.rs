pub mod aggregate;
pub mod cli;
pub mod config;
pub mod pricing;
pub mod render;
pub mod sources;

pub fn run(args: &[String]) -> (String, String, i32) {
    cli::run(args)
}
