mod aggregate;
pub mod cli;
pub mod config;
pub mod local;
pub mod pricing;
pub mod render;
pub mod sources;

pub const USAGE: &str = "kf usage [--repo DIR] [--source S] [--prices FILE] [--claude-root DIR] [--codex-root DIR] [--days N] [--since D] [--top N] [--week W] [--out FILE]";
pub const USAGE_REPORT: &str = "kf report [--week W] [--out FILE] [--print] [--repo DIR] [--source S] [--prices FILE] [--claude-root DIR] [--codex-root DIR] [--days N] [--since D] [--top N]";

pub fn run(args: &[String]) -> (String, String, i32) {
    cli::run(args)
}
