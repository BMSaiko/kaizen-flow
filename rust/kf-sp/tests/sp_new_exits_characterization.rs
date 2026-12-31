#![cfg(test)]

fn sp_new(args: &[&str]) -> (String, String, i32) {
    let full: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    kf_sp::sp_new::run(&full)
}

fn expect(args: &[&str], message: &str, rc: i32) {
    let (out, err, code) = sp_new(args);
    assert_eq!((out.as_str(), code), ("", rc), "{args:?}: {err}");
    assert_eq!(err, message, "{args:?}");
}

#[test]
fn rejected_command_lines_keep_messages_and_codes() {
    expect(&["--slug"], "kf sp-new: --slug sem valor\n", 2);
    expect(&["--slug", "a"], "kf sp-new: falta --project\n", 2);
    expect(
        &["--project", ".."],
        "kf sp-new: valor inválido para --project: ..\n",
        2,
    );
    expect(
        &["--risco", "x"],
        "kf sp-new: valor inválido para --risco: x\n",
        2,
    );
    expect(
        &["--escalar", "x"],
        "kf sp-new: valor inválido para --escalar: x\n",
        2,
    );
    expect(
        &["--horas", "x"],
        "kf sp-new: valor inválido para --horas: x\n",
        2,
    );
    expect(
        &["--nope", "x"],
        "kf sp-new: argumento desconhecido --nope\n",
        2,
    );
    expect(
        &["--forcar", " "],
        "kf sp-new: --forcar exige um motivo numa só linha\n",
        1,
    );
    expect(
        &[
            "--project",
            "p",
            "--ui",
            "--sem-aviso-janela",
            "--depends-on",
            "a",
            "b",
            "--restricoes",
            "r",
            "--permitir",
            "c",
            "--parar-se",
            "x,y",
            "--root",
            "/nonexistent-kf-root",
        ],
        "erro: --root '/nonexistent-kf-root' não existe; nada foi criado\n",
        1,
    );
    expect(
        &["--project", "p"],
        "erro: falta --priority (ou --ficheiros e --horas, que propõem o escalão e a prioridade P2)\n",
        1,
    );
    let (_, err, rc) = sp_new(&["--project", "p", "--priority", "P2", "--permissoes", ""]);
    assert_eq!(rc, 2, "{err}");
    assert!(err.starts_with("erro: --permissoes vazio"), "{err}");
    let (_, err, rc) = sp_new(&["--project", "p", "--priority", "P2", "--date", "x"]);
    assert_eq!(rc, 1, "{err}");
    assert!(
        err.ends_with("kf sp-new: --date inválido 'x' (AAAA-MM-DD)\n"),
        "{err}"
    );
}
