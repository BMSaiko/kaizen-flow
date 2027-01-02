use kf_sp::gates::parse_gates;

#[test]
fn block_scalar_commands_are_read_as_their_content() {
    let text = "---\ngates:\n  - cmd: |-\n      echo one\n      echo two\n    timeout: 60\n  - cmd: >\n      cargo test\n      --all\n  - cmd: true\nperfil: x\n---\n";
    let commands: Vec<String> = parse_gates(text).into_iter().map(|g| g.cmd).collect();
    assert_eq!(commands, ["echo one\necho two", "cargo test --all", "true"]);
}
