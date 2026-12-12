const MAX_CHARS: usize = 1600;
const MIN_CHARS: usize = 40;

pub fn chunks(path: &str, text: &str, max_chunks: usize) -> Vec<String> {
    let title = path
        .rsplit('/')
        .next()
        .unwrap_or(path)
        .trim_end_matches(".md");
    let body = strip_frontmatter(text);
    let mut out: Vec<String> = Vec::new();
    let mut current = String::new();
    for paragraph in body.split("\n\n") {
        let paragraph = paragraph.trim();
        if paragraph.is_empty() {
            continue;
        }
        if !current.is_empty() && current.chars().count() + paragraph.chars().count() > MAX_CHARS {
            out.push(std::mem::take(&mut current));
            if out.len() >= max_chunks {
                break;
            }
        }
        if !current.is_empty() {
            current.push_str("\n\n");
        }
        current.push_str(paragraph);
        while current.chars().count() > MAX_CHARS {
            let head: String = current.chars().take(MAX_CHARS).collect();
            let tail: String = current.chars().skip(MAX_CHARS).collect();
            out.push(head);
            current = tail;
            if out.len() >= max_chunks {
                break;
            }
        }
        if out.len() >= max_chunks {
            break;
        }
    }
    let keep_tail =
        current.chars().count() >= MIN_CHARS || (out.is_empty() && !current.trim().is_empty());
    if out.len() < max_chunks && keep_tail {
        out.push(current);
    }
    out.truncate(max_chunks);
    if out.is_empty() {
        out.push(String::new());
    }
    out.into_iter()
        .map(|c| format!("{title}\n\n{c}").trim().to_string())
        .collect()
}

fn strip_frontmatter(text: &str) -> &str {
    let Some(rest) = text.strip_prefix("---\n") else {
        return text;
    };
    match rest.find("\n---") {
        Some(end) => {
            let after = &rest[end + 4..];
            after.strip_prefix('\n').unwrap_or(after)
        }
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefixes_title_and_strips_frontmatter() {
        let out = chunks(
            "a/b/nota.md",
            "---\nx: 1\n---\ncorpo da nota com texto suficiente para contar",
            3,
        );
        assert_eq!(out.len(), 1);
        assert!(out[0].starts_with("nota\n\ncorpo"));
        assert!(!out[0].contains("x: 1"));
    }

    #[test]
    fn caps_the_number_of_chunks() {
        let body = (0..200)
            .map(|i| format!("paragraph number {i} with enough words to fill the space"))
            .collect::<Vec<_>>()
            .join("\n\n");
        let out = chunks("n.md", &body, 3);
        assert_eq!(out.len(), 3);
    }

    #[test]
    fn splits_a_single_huge_paragraph() {
        let body = "palavra ".repeat(1000);
        let out = chunks("n.md", &body, 4);
        assert!(out.len() >= 2 && out.len() <= 4);
        assert!(out.iter().all(|c| c.chars().count() <= MAX_CHARS + 10));
    }

    #[test]
    fn empty_note_still_has_a_chunk_with_its_title() {
        let out = chunks("vazia.md", "", 3);
        assert_eq!(out, vec!["vazia".to_string()]);
    }

    #[test]
    fn unterminated_frontmatter_is_kept() {
        let out = chunks(
            "n.md",
            "---\nsem fecho e com texto longo o bastante para ficar",
            2,
        );
        assert!(out[0].contains("sem fecho"));
    }
}
