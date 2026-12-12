mod bench;
mod chunk;
mod embed;
mod index;
mod lexical;
mod search;
mod semantic;

pub use bench::{evaluate, Outcome, Question, Report, Semantic};
pub use chunk::chunks;
pub use embed::{normalize, Embed};
pub use index::{status, Index, Status, SyncStats};
pub use lexical::{fold, rank, rank_bm25, stems, Doc, Hit};
pub use semantic::{fuse, rank_semantic};

const USAGE: &str = "usage: kf search bench [--root DIR] --questions FILE [--k N] [--threshold PCT] [--semantic] [--chunks N]\n       kf search index [--root DIR] [--chunks N]\n       kf search status [--root DIR] [--chunks N]\n       kf search recall <text> [--root DIR] [--k N] [--chunks N] [--semantic-only]\n       kf search query <text> [--root DIR] [--k N] [--chunks N] [--lexical]\n";

pub fn run(args: &[String]) -> (String, String, i32) {
    match args.first().map(String::as_str) {
        Some("bench") => bench::run_bench(&args[1..]),
        Some("index") => search::run_index(&args[1..]),
        Some("status") => search::run_status(&args[1..]),
        Some("recall") => search::run_recall(&args[1..]),
        Some("query") => search::run_query(&args[1..]),
        _ => (String::new(), USAGE.to_string(), 2),
    }
}
