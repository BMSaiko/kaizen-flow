const STOPWORDS: &[&str] = &[
    "que", "como", "qual", "quais", "para", "por", "com", "sem", "uma", "uns", "umas", "dos",
    "das", "nos", "nas", "aos", "num", "numa", "entre", "sobre", "foi", "foram", "ser", "ter",
    "tem", "tinha", "ficou", "ficaram", "esta", "este", "isto", "isso", "ele", "ela", "mais",
    "menos", "quando", "onde", "porque", "pelo", "pela", "pelos", "pelas", "seu", "sua", "nao",
    "sim", "ate", "ainda", "ja", "ha", "vale", "pena", "faz", "sentido", "the", "and", "for",
    "from", "with", "what", "how", "was", "are",
];

const STEM_LEN: usize = 6;
const MIN_TERM: usize = 3;

pub struct Doc {
    pub path: String,
    pub text: String,
    pub folded: String,
    pub words: usize,
}

impl Doc {
    pub fn new(path: &str, text: &str) -> Doc {
        let folded = fold(text);
        let words = folded.split_whitespace().count();
        Doc {
            path: path.to_string(),
            text: text.to_string(),
            folded,
            words,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    pub path: String,
    pub distinct: usize,
    pub occurrences: usize,
}

pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'í' | 'ì' | 'î' | 'ï' => 'i',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' => 'o',
            'ú' | 'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            other => other,
        })
        .collect()
}

pub fn stems(query: &str) -> Vec<String> {
    let folded = fold(query);
    let mut out: Vec<String> = Vec::new();
    for word in folded.split(|c: char| !c.is_alphanumeric()) {
        if word.chars().count() < MIN_TERM || STOPWORDS.contains(&word) {
            continue;
        }
        let stem: String = word.chars().take(STEM_LEN).collect();
        if !out.contains(&stem) {
            out.push(stem);
        }
    }
    out
}

pub fn rank(terms: &[String], docs: &[Doc], k: usize) -> Vec<Hit> {
    if terms.is_empty() {
        return Vec::new();
    }
    let mut hits: Vec<Hit> = docs
        .iter()
        .filter_map(|doc| {
            let mut distinct = 0;
            let mut occurrences = 0;
            for term in terms {
                let n = doc.folded.matches(term.as_str()).count();
                if n > 0 {
                    distinct += 1;
                    occurrences += n;
                }
            }
            (distinct > 0).then(|| Hit {
                path: doc.path.clone(),
                distinct,
                occurrences,
            })
        })
        .collect();
    hits.sort_by(|a, b| {
        b.distinct
            .cmp(&a.distinct)
            .then(b.occurrences.cmp(&a.occurrences))
            .then(a.path.cmp(&b.path))
    });
    hits.truncate(k);
    hits
}

const BM25_K1: f64 = 1.2;
const BM25_B: f64 = 0.75;

pub fn rank_bm25(terms: &[String], docs: &[Doc], k: usize) -> Vec<Hit> {
    if terms.is_empty() || docs.is_empty() {
        return Vec::new();
    }
    let n = docs.len() as f64;
    let avg_len = docs.iter().map(|d| d.words).sum::<usize>() as f64 / n;
    let counts: Vec<Vec<usize>> = docs
        .iter()
        .map(|d| {
            terms
                .iter()
                .map(|t| d.folded.matches(t.as_str()).count())
                .collect()
        })
        .collect();
    let idf: Vec<f64> = (0..terms.len())
        .map(|i| {
            let df = counts.iter().filter(|c| c[i] > 0).count() as f64;
            ((n - df + 0.5) / (df + 0.5) + 1.0).ln()
        })
        .collect();
    let mut scored: Vec<(f64, Hit)> = docs
        .iter()
        .zip(counts.iter())
        .filter_map(|(doc, c)| {
            let norm = 1.0 - BM25_B + BM25_B * (doc.words as f64 / avg_len.max(1.0));
            let mut score = 0.0;
            let mut distinct = 0;
            let mut occurrences = 0;
            for (i, &tf) in c.iter().enumerate() {
                if tf > 0 {
                    let tf = tf as f64;
                    score += idf[i] * tf * (BM25_K1 + 1.0) / (tf + BM25_K1 * norm);
                    distinct += 1;
                    occurrences += c[i];
                }
            }
            (distinct > 0).then(|| {
                (
                    score,
                    Hit {
                        path: doc.path.clone(),
                        distinct,
                        occurrences,
                    },
                )
            })
        })
        .collect();
    scored.sort_by(|a, b| {
        b.0.partial_cmp(&a.0)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.1.path.cmp(&b.1.path))
    });
    scored.truncate(k);
    scored.into_iter().map(|(_, h)| h).collect()
}
