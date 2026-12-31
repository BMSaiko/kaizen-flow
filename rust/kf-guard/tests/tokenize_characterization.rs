#![cfg(test)]
use kf_guard::repo_guard::tokenize;

const INPUTS: &[&str] = &[
    "",
    "   \t\r ",
    "git commit -m 'a b'",
    "git commit -m '$HOME stays' $HOME",
    "echo 'unterminated $x",
    "echo \"a \\\" b \\$ c \\` d \\\\ e \\n f\"",
    "echo \"unterminated",
    "git \\\ncommit",
    "cat <<EOF\ngit push\nEOF\ngit status",
    "cat <<-'END' && ls\n  body\n  END\nls",
    "cat << \"END\"\nbody\nEND\nls",
    "cat <<A <<B\n1\nA\n2\nB\nls",
    "cat <<<word\nls",
    "cat << \nls",
    "cat <<EOF\nnever closed",
    "a $(git push) b",
    "a `git push` b; c | d && e || f (g) & h",
    "x=1 'y'z \"\" '' end",
    "'$a'\ngit",
];

#[test]
fn tokenize_keeps_its_recorded_decisions() {
    let actual: String = INPUTS
        .iter()
        .map(|input| {
            let commands: Vec<String> = tokenize(input)
                .iter()
                .map(|command| {
                    let mut literal: Vec<_> = command.literal.iter().collect();
                    literal.sort();
                    format!("{:?}{literal:?}", command.toks)
                })
                .collect();
            format!("{input:?} => {}\n", commands.join(" ; "))
        })
        .collect();
    if std::env::var_os("KF_BLESS").is_some() {
        std::fs::write("tests/golden/tokenize.txt", &actual).unwrap();
    }
    let recorded = std::fs::read_to_string("tests/golden/tokenize.txt").unwrap();
    assert_eq!(actual, recorded);
}
