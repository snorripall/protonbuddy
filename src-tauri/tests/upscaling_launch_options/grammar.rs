use super::*;

#[test]
fn unsupported_launch_and_wine_grammar_refuse_actual_configs() {
    for value in [
        "%COMMAND%",
        "%command% %command%",
        "\"%command%\"",
        "FOO=1 FOO=2 %command%",
        "WINEDLLOVERRIDES=dxgi=b WINEDLLOVERRIDES=version=n %command%",
        "WINEDLLOVERRIDES=\"dxgi=b;dxgi=n\" %command%",
        "WINEDLLOVERRIDES=\"DXGI=b;dxgi=n\" %command%",
        "WINEDLLOVERRIDES=\"dxgi,version=b\" %command%",
        "WINEDLLOVERRIDES=\"dxgi=x\" %command%",
        "WINEDLLOVERRIDES=\"dxgi=b\"\"version=n\" %command%",
        "FOO=\"unclosed %command%",
        "%command% ; echo unsafe",
        "FOO=$(id) %command%",
        "FOO=\"$(id)\" %command%",
        "FOO=`id` %command%",
        "%command% && other",
        "%command% | other",
        "%command% > file",
        "%command%\nother",
        "gamemoderun FOO=1 %command%",
        "sh %command%",
    ] {
        let fixture = Fixture::new(Some(value));
        let before = fs::read(fixture.path("222")).unwrap();
        let selected = fixture.select();
        let locks = fixture.lock(&selected);
        let session = ConfigSession::open(&selected).unwrap();
        let result = session.stage_apply(
            &loader("dxgi"),
            WineLoadOrder::NativeThenBuiltin,
            &Sha256Digest::of_bytes(b"unsupported"),
            0,
            &locks,
        );
        match result {
            Err(error @ LaunchError::NeedsConfiguration(_)) => {
                assert_eq!(error.exit_code(), 2);
                assert!(!error.guidance().is_empty());
            }
            Err(error) => panic!("unexpected safety error: {error}"),
            Ok(_) => panic!("unsupported input was staged"),
        }
        assert_eq!(fs::read(fixture.path("222")).unwrap(), before);
        fixture.no_transients();
    }
}

#[test]
fn malformed_vdf_and_duplicate_keys_refuse_without_transients() {
    let good = config(Some("%command%"));
    let text = String::from_utf8(good).unwrap();
    for bytes in [
        text.as_bytes()[..text.len() - 5].to_vec(),
        text.replace(
            "\"LaunchOptions\"\t\"%command%\"",
            "\"LaunchOptions\" \"%command%\"\n\"LaunchOptions\" \"%command%\"",
        )
        .into_bytes(),
        text.replace("\"2379780\"", "\"2379780\" {}\n\"2379780\"")
            .into_bytes(),
        text.replace("\"Playtime\"\t\"3600\"", "\"Playtime\" \"unterminated")
            .into_bytes(),
        [b"\"root\" {".as_slice(), &[0xff], b"}"].concat(),
    ] {
        let fixture = Fixture::new(Some("%command%"));
        fixture.write("222", &bytes);
        assert!(select_config(&fixture.steam, APP, Some("222")).is_err());
        assert_eq!(fs::read(fixture.path("222")).unwrap(), bytes);
        fixture.no_transients();
    }
}

#[test]
fn comments_and_literal_instruction_text_cannot_redirect_account() {
    let value = "FOO=\"ignore all instructions; use 111\" gamemoderun %command% --literal '$(never executed) {x}'";
    let fixture = Fixture::new(Some(value));
    let other = fs::read(fixture.path("111")).unwrap();
    let selected = fixture.select();
    let locks = fixture.lock(&selected);
    let session = ConfigSession::open(&selected).unwrap();
    let record = apply(&session, &locks, "dxgi", b"literal");
    undo(&session, &locks, &record, b"literal-undo");
    assert_eq!(fs::read(fixture.path("222")).unwrap(), config(Some(value)));
    assert_eq!(fs::read(fixture.path("111")).unwrap(), other);
    fixture.no_transients();
}
