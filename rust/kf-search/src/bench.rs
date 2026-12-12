use crate::embed::{Bge, Embed};
use crate::lexical::{rank, rank_bm25, stems, Doc};
use crate::semantic::{fuse, rank_semantic};
use std::fs;
use std::path::{Path, PathBuf};

const SKIP_DIRS: &[&str] = &["node_modules", "target"];
const DEFAULT_K: usize = 5;
const DEFAULT_THRESHOLD: f64 = 10.0;
pub const DEFAULT_CHUNKS: usize = 3;

#[derive(Debug, Clone)]
pub struct Question {
    pub id: u64,
    pub text: String,
    pub expected: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct Outcome {
    pub id: u64,
    pub grep_rank: Option<usize>,
    pub bm25_rank: Option<usize>,
    pub semantic_rank: Option<usize>,
    pub hybrid_rank: Option<usize>,
}

impl Outcome {
    pub fn grep_passed(&self) -> bool {
        self.grep_rank.is_some()
    }

    pub fn bm25_passed(&self) -> bool {
        self.bm25_rank.is_some()
    }
}

#[derive(Debug, Clone)]
pub struct Report {
    pub k: usize,
    pub threshold: f64,
    pub docs: usize,
    pub semantic: bool,
    pub outcomes: Vec<Outcome>,
}

impl Report {
    fn rate(&self, failures: usize) -> f64 {
        if self.outcomes.is_empty() {
            return 0.0;
        }
        100.0 * failures as f64 / self.outcomes.len() as f64
    }

    pub fn grep_failures(&self) -> usize {
        self.outcomes.iter().filter(|o| !o.grep_passed()).count()
    }

    pub fn bm25_failures(&self) -> usize {
        self.outcomes.iter().filter(|o| !o.bm25_passed()).count()
    }

    pub fn semantic_failures(&self) -> usize {
        self.outcomes
            .iter()
            .filter(|o| o.semantic_rank.is_none())
            .count()
    }

    pub fn hybrid_failures(&self) -> usize {
        self.outcomes
            .iter()
            .filter(|o| o.hybrid_rank.is_none())
            .count()
    }

    pub fn semantic_failure_rate(&self) -> f64 {
        self.rate(self.semantic_failures())
    }

    pub fn hybrid_failure_rate(&self) -> f64 {
        self.rate(self.hybrid_failures())
    }

    pub fn semantic_beats_bm25(&self) -> bool {
        self.semantic && self.semantic_failures() < self.bm25_failures()
    }

    pub fn hybrid_beats_bm25(&self) -> bool {
        self.semantic && self.hybrid_failures() < self.bm25_failures()
    }

    pub fn grep_failure_rate(&self) -> f64 {
        self.rate(self.grep_failures())
    }

    pub fn bm25_failure_rate(&self) -> f64 {
        self.rate(self.bm25_failures())
    }

    pub fn decision(&self) -> &'static str {
        if self.bm25_failure_rate() > self.threshold {
            "go"
        } else {
            "no-go"
        }
    }

    pub fn render(&self) -> String {
        let fmt = |r: Option<usize>| r.map_or("-".to_string(), |r| r.to_string());
        let mut out = String::new();
        if self.semantic {
            out.push_str("id  grep  bm25  sem   hybrid\n");
        } else {
            out.push_str("id  grep  bm25\n");
        }
        for o in &self.outcomes {
            if self.semantic {
                out.push_str(&format!(
                    "{:<3} {:<5} {:<5} {:<5} {}\n",
                    o.id,
                    fmt(o.grep_rank),
                    fmt(o.bm25_rank),
                    fmt(o.semantic_rank),
                    fmt(o.hybrid_rank)
                ));
            } else {
                out.push_str(&format!(
                    "{:<3} {:<5} {}\n",
                    o.id,
                    fmt(o.grep_rank),
                    fmt(o.bm25_rank)
                ));
            }
        }
        out.push_str(&format!(
            "docs {} · questions {} · k {} · grep_failure_rate {:.1}% · bm25_failure_rate {:.1}% · threshold {:.1}% · decision {} (on bm25)\n",
            self.docs,
            self.outcomes.len(),
            self.k,
            self.grep_failure_rate(),
            self.bm25_failure_rate(),
            self.threshold,
            self.decision()
        ));
        if self.semantic {
            out.push_str(&format!(
                "semantic_failure_rate {:.1}% · hybrid_failure_rate {:.1}% · recall@{} grep {:.1}% bm25 {:.1}% semantic {:.1}% hybrid {:.1}% · semantic_beats_bm25 {} · hybrid_beats_bm25 {}\n",
                self.semantic_failure_rate(),
                self.hybrid_failure_rate(),
                self.k,
                100.0 - self.grep_failure_rate(),
                100.0 - self.bm25_failure_rate(),
                100.0 - self.semantic_failure_rate(),
                100.0 - self.hybrid_failure_rate(),
                self.semantic_beats_bm25(),
                self.hybrid_beats_bm25()
            ));
        }
        out
    }
}

pub fn parse_questions(raw: &str) -> Result<Vec<Question>, String> {
    let value: serde_json::Value =
        serde_json::from_str(raw).map_err(|e| format!("invalid questions json: {e}"))?;
    let items = value
        .as_array()
        .ok_or_else(|| "questions json must be an array".to_string())?;
    let mut out = Vec::new();
    for (index, item) in items.iter().enumerate() {
        let id = item
            .get("id")
            .and_then(|v| v.as_u64())
            .unwrap_or(index as u64 + 1);
        let text = item
            .get("question")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("question {id}: missing text"))?
            .to_string();
        let expected: Vec<String> = item
            .get("expected")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
        if expected.is_empty() {
            return Err(format!("question {id}: no expected notes"));
        }
        out.push(Question { id, text, expected });
    }
    if out.is_empty() {
        return Err("questions json is empty".to_string());
    }
    Ok(out)
}

fn collect(dir: &Path, root: &Path, skip: &Path, docs: &mut Vec<Doc>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for path in paths {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') || SKIP_DIRS.contains(&name) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            collect(&path, root, skip, docs);
        } else if meta.is_file() && path.extension().is_some_and(|e| e == "md") && path != skip {
            let Ok(text) = fs::read_to_string(&path) else {
                continue;
            };
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            docs.push(Doc::new(&rel, &text));
        }
    }
}

pub(crate) fn load_docs(root: &Path, skip: &Path) -> Vec<Doc> {
    let mut docs = Vec::new();
    collect(root, root, skip, &mut docs);
    docs
}

pub struct Semantic<'a> {
    pub embedder: &'a mut dyn Embed,
    pub vectors: &'a [(String, Vec<f32>)],
}

const FUSION_DEPTH: usize = 50;

pub fn evaluate(
    questions: &[Question],
    docs: &[Doc],
    k: usize,
    threshold: f64,
    mut semantic: Option<Semantic>,
) -> Result<Report, String> {
    let mut outcomes = Vec::new();
    for q in questions {
        let terms = stems(&q.text);
        let position = |paths: Vec<String>| {
            paths
                .iter()
                .position(|p| q.expected.iter().any(|e| e == p))
                .map(|p| p + 1)
        };
        let paths = |hits: Vec<crate::lexical::Hit>| -> Vec<String> {
            hits.into_iter().map(|h| h.path).collect()
        };
        let (semantic_rank, hybrid_rank) = match semantic.as_mut() {
            Some(s) => {
                let query = s
                    .embedder
                    .embed(std::slice::from_ref(&q.text))?
                    .into_iter()
                    .next()
                    .ok_or_else(|| "embedder returned no vector".to_string())?;
                let sem = rank_semantic(&query, s.vectors, FUSION_DEPTH);
                let lex = paths(rank_bm25(&terms, docs, FUSION_DEPTH));
                let hybrid = fuse(&[lex, sem.clone()], k);
                let mut sem_k = sem;
                sem_k.truncate(k);
                (position(sem_k), position(hybrid))
            }
            None => (None, None),
        };
        outcomes.push(Outcome {
            id: q.id,
            grep_rank: position(paths(rank(&terms, docs, k))),
            bm25_rank: position(paths(rank_bm25(&terms, docs, k))),
            semantic_rank,
            hybrid_rank,
        });
    }
    Ok(Report {
        k,
        threshold,
        docs: docs.len(),
        semantic: semantic.is_some(),
        outcomes,
    })
}

pub(crate) struct Options {
    pub(crate) root: Option<PathBuf>,
    pub(crate) questions: Option<PathBuf>,
    pub(crate) k: usize,
    pub(crate) threshold: f64,
    pub(crate) semantic: bool,
    pub(crate) chunks: usize,
}

pub(crate) fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut opts = Options {
        root: None,
        questions: None,
        k: DEFAULT_K,
        threshold: DEFAULT_THRESHOLD,
        semantic: false,
        chunks: DEFAULT_CHUNKS,
    };
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--semantic" {
            opts.semantic = true;
            i += 1;
            continue;
        }
        let value = |i: usize| {
            args.get(i + 1)
                .cloned()
                .ok_or_else(|| format!("{} needs a value", args[i]))
        };
        match args[i].as_str() {
            "--root" => opts.root = Some(PathBuf::from(value(i)?)),
            "--questions" => opts.questions = Some(PathBuf::from(value(i)?)),
            "--k" => {
                opts.k = value(i)?
                    .parse::<usize>()
                    .ok()
                    .filter(|k| *k > 0)
                    .ok_or_else(|| "--k must be a positive integer".to_string())?
            }
            "--threshold" => {
                opts.threshold = value(i)?
                    .parse::<f64>()
                    .ok()
                    .filter(|t| (0.0..=100.0).contains(t))
                    .ok_or_else(|| "--threshold must be between 0 and 100".to_string())?
            }
            "--chunks" => {
                opts.chunks = value(i)?
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n > 0)
                    .ok_or_else(|| "--chunks must be a positive integer".to_string())?
            }
            other => return Err(format!("unknown option {other}")),
        }
        i += 2;
    }
    Ok(opts)
}

pub(crate) fn run_bench(args: &[String]) -> (String, String, i32) {
    let opts = match parse_args(args) {
        Ok(o) => o,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
    };
    let Some(questions_path) = opts.questions else {
        return (
            String::new(),
            "kf search: --questions is required\n".to_string(),
            2,
        );
    };
    let root = match opts.root {
        Some(r) => r,
        None => match std::env::current_dir() {
            Ok(d) => d,
            Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
        },
    };
    if !root.is_dir() {
        return (
            String::new(),
            format!("kf search: root {} is not a directory\n", root.display()),
            2,
        );
    }
    let raw = match fs::read_to_string(&questions_path) {
        Ok(r) => r,
        Err(e) => {
            return (
                String::new(),
                format!("kf search: {}: {e}\n", questions_path.display()),
                2,
            )
        }
    };
    let questions = match parse_questions(&raw) {
        Ok(q) => q,
        Err(e) => return (String::new(), format!("kf search: {e}\n"), 2),
    };
    let skip = fs::canonicalize(&questions_path).unwrap_or(questions_path);
    let root = fs::canonicalize(&root).unwrap_or(root);
    let docs = load_docs(&root, &skip);
    let missing: Vec<&String> = questions
        .iter()
        .flat_map(|q| q.expected.iter())
        .filter(|e| !docs.iter().any(|d| &d.path == *e))
        .collect();
    if !missing.is_empty() {
        let list: Vec<&str> = missing.iter().map(|s| s.as_str()).collect();
        return (
            String::new(),
            format!("kf search: expected notes not found: {}\n", list.join(", ")),
            2,
        );
    }
    let report = if opts.semantic {
        let mut embedder = match Bge::load() {
            Ok(e) => e,
            Err(e) => return (String::new(), format!("kf search: {e}\n"), 1),
        };
        let vectors = match crate::search::sync_vectors(&root, &docs, opts.chunks, &mut embedder) {
            Ok(v) => v,
            Err(e) => return (String::new(), format!("kf search: {e}\n"), 1),
        };
        evaluate(
            &questions,
            &docs,
            opts.k,
            opts.threshold,
            Some(Semantic {
                embedder: &mut embedder,
                vectors: &vectors,
            }),
        )
    } else {
        evaluate(&questions, &docs, opts.k, opts.threshold, None)
    };
    match report {
        Ok(r) => (r.render(), String::new(), 0),
        Err(e) => (String::new(), format!("kf search: {e}\n"), 1),
    }
}
