use std::collections::HashMap;

pub fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

pub fn rank_semantic(query: &[f32], vectors: &[(String, Vec<f32>)], k: usize) -> Vec<String> {
    let mut best: HashMap<&str, f32> = HashMap::new();
    for (path, vector) in vectors {
        if vector.len() != query.len() {
            continue;
        }
        let score = dot(query, vector);
        let entry = best.entry(path.as_str()).or_insert(f32::MIN);
        if score > *entry {
            *entry = score;
        }
    }
    let mut scored: Vec<(&str, f32)> = best.into_iter().collect();
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(b.0))
    });
    scored.truncate(k);
    scored.into_iter().map(|(p, _)| p.to_string()).collect()
}

const RRF_K: f64 = 60.0;

pub fn fuse(lists: &[Vec<String>], k: usize) -> Vec<String> {
    let mut scores: HashMap<&str, f64> = HashMap::new();
    for list in lists {
        for (rank, path) in list.iter().enumerate() {
            *scores.entry(path.as_str()).or_insert(0.0) += 1.0 / (RRF_K + rank as f64 + 1.0);
        }
    }
    let mut scored: Vec<(&str, f64)> = scores.into_iter().collect();
    scored.sort_by(|a, b| {
        b.1.partial_cmp(&a.1)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.0.cmp(b.0))
    });
    scored.truncate(k);
    scored.into_iter().map(|(p, _)| p.to_string()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(path: &str, x: f32, y: f32) -> (String, Vec<f32>) {
        (path.to_string(), vec![x, y])
    }

    #[test]
    fn ranks_by_best_chunk_per_doc() {
        let vectors = vec![
            v("a.md", 0.0, 1.0),
            v("a.md", 1.0, 0.0),
            v("b.md", 0.6, 0.8),
        ];
        let out = rank_semantic(&[1.0, 0.0], &vectors, 5);
        assert_eq!(out, vec!["a.md", "b.md"]);
    }

    #[test]
    fn skips_vectors_of_other_dimensions() {
        let vectors = vec![
            ("a.md".to_string(), vec![1.0, 0.0, 0.0]),
            v("b.md", 1.0, 0.0),
        ];
        assert_eq!(rank_semantic(&[1.0, 0.0], &vectors, 5), vec!["b.md"]);
    }

    #[test]
    fn truncates_to_k() {
        let vectors = vec![
            v("a.md", 1.0, 0.0),
            v("b.md", 0.5, 0.5),
            v("c.md", 0.0, 1.0),
        ];
        assert_eq!(rank_semantic(&[1.0, 0.0], &vectors, 2).len(), 2);
    }

    #[test]
    fn fuse_prefers_docs_in_both_lists() {
        let lists = vec![
            vec!["a.md".to_string(), "b.md".to_string()],
            vec!["c.md".to_string(), "b.md".to_string()],
        ];
        assert_eq!(fuse(&lists, 3)[0], "b.md");
    }

    #[test]
    fn fuse_of_nothing_is_empty() {
        assert!(fuse(&[], 5).is_empty());
        assert!(rank_semantic(&[1.0], &[], 5).is_empty());
    }
}
