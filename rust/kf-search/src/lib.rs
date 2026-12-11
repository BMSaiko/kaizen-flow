mod bench;
mod lexical;

pub use bench::{run, Outcome, Question, Report};
pub use lexical::{fold, rank, rank_bm25, stems, Doc, Hit};
