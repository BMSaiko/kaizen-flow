use kf_quality::auditar::python_syntax_error;

#[test]
fn valid_modern_python_has_no_error() {
    let src = "from __future__ import annotations\n\ntype Pair[T] = tuple[T, T]\n\n\ndef first[T](p: Pair[T]) -> T:\n    match p:\n        case (a, _):\n            return a\n\n\nprint(f\"{first((1, 2))!r:>4}\")\n";
    assert_eq!(python_syntax_error(src), None);
}

#[test]
fn empty_source_has_no_error() {
    assert_eq!(python_syntax_error(""), None);
}

#[test]
fn unclosed_paren_reports_the_line_and_text() {
    let (line, msg, text) = python_syntax_error("x = 1\ny = (1,\nz = 2\n").expect("error");
    assert!(line >= 2, "{line}");
    assert!(!msg.is_empty());
    assert!(!text.is_empty());
}

#[test]
fn bad_indent_reports_the_offending_line() {
    let (line, _, text) = python_syntax_error("def f():\nreturn 1\n").expect("error");
    assert_eq!(line, 2);
    assert_eq!(text, "return 1");
}

#[test]
fn invalid_statement_is_flagged() {
    assert!(python_syntax_error("def (:\n").is_some());
}
