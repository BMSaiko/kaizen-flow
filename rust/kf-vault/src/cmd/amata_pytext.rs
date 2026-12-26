pub use kf_core::pytext::{splitlines, strip as py_strip};

pub(crate) fn count_chars_before(text: &str, byte: usize) -> usize {
    text[..byte].chars().count()
}

pub(crate) fn slice_chars(chars: &[char], from: usize, to: usize) -> String {
    let to = to.min(chars.len());
    let from = from.min(to);
    chars[from..to].iter().collect()
}
