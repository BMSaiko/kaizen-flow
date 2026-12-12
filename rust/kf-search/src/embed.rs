use fastembed::{Bgem3Embedding, Bgem3InitOptions, Bgem3Model};
use std::path::PathBuf;

pub trait Embed {
    fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, String>;
    fn id(&self) -> String;
}

pub struct Bge {
    inner: Bgem3Embedding,
}

const BATCH: usize = 16;
const MAX_LENGTH: usize = 512;

pub fn cache_root() -> PathBuf {
    if let Ok(dir) = std::env::var("KF_SEARCH_CACHE") {
        return PathBuf::from(dir);
    }
    if let Ok(dir) = std::env::var("XDG_CACHE_HOME") {
        return PathBuf::from(dir).join("kf-search");
    }
    match std::env::var("HOME") {
        Ok(home) => PathBuf::from(home).join(".cache").join("kf-search"),
        Err(_) => PathBuf::from(".kf-search-cache"),
    }
}

impl Bge {
    pub fn load() -> Result<Bge, String> {
        let options = Bgem3InitOptions::new(Bgem3Model::BGEM3Q)
            .with_cache_dir(cache_root().join("models"))
            .with_max_length(MAX_LENGTH)
            .with_show_download_progress(true);
        let inner =
            Bgem3Embedding::try_new(options).map_err(|e| format!("embedding model: {e}"))?;
        Ok(Bge { inner })
    }
}

impl Embed for Bge {
    fn embed(&mut self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let out = self
            .inner
            .embed(texts, Some(BATCH))
            .map_err(|e| format!("embedding: {e}"))?;
        Ok(out.dense.into_iter().map(normalize).collect())
    }

    fn id(&self) -> String {
        format!("bge-m3-int8:{MAX_LENGTH}")
    }
}

pub fn normalize(mut v: Vec<f32>) -> Vec<f32> {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 0.0 {
        for x in &mut v {
            *x /= norm;
        }
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalize_gives_unit_length() {
        let v = normalize(vec![3.0, 4.0]);
        assert!((v[0] - 0.6).abs() < 1e-6 && (v[1] - 0.8).abs() < 1e-6);
    }

    #[test]
    fn normalize_keeps_zero_vector() {
        assert_eq!(normalize(vec![0.0, 0.0]), vec![0.0, 0.0]);
    }
}
