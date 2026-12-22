use kf_usage::pricing::Pricing;
use kf_usage::sources::scan_claude;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

fn projects_root() -> PathBuf {
    std::env::var_os("KF_CLAUDE_PROJECTS")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".claude/projects")
        })
}

pub(crate) fn costs(extra: &[String]) -> Result<HashMap<String, f64>, String> {
    let mut known: HashSet<String> = crate::sp_resolve::central_sps()
        .into_iter()
        .map(|sp| sp.slug)
        .collect();
    known.extend(extra.iter().cloned());
    let root = projects_root();
    let mut owners: HashMap<String, Vec<_>> = HashMap::new();
    let (usage, mentions) = scan_claude(&root, Some(&known));
    for mention in mentions {
        owners
            .entry(mention.session.clone())
            .or_default()
            .push(mention);
    }
    let pricing = Pricing::load(None)?;
    let mut out: HashMap<String, f64> = HashMap::new();
    for r in usage.records {
        let Some(mentions) = owners.get(&r.session) else {
            continue;
        };
        let after = mentions.partition_point(|m| m.ts <= r.ts);
        let slug = &mentions[after.saturating_sub(1)].slug;
        if let Some(cost) = pricing.cost(r.input, r.output, r.cache_read, r.cache_write, &r.model) {
            *out.entry(slug.clone()).or_default() += cost;
        }
    }
    Ok(out)
}
