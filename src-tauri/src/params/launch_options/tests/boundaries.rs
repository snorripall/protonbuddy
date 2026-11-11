use super::*;

const UNICODE_SPACES: &[char] = &[
    '\u{85}', '\u{a0}', '\u{1680}', '\u{2000}', '\u{2001}', '\u{2002}', '\u{2003}', '\u{2004}',
    '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200a}', '\u{2028}', '\u{2029}',
    '\u{202f}', '\u{205f}', '\u{3000}',
];
const CONTROLS: &[&str] = &[
    "!", "if", "then", "else", "elif", "fi", "case", "esac", "for", "in", "do", "done", "while",
    "until", "select", "function", "time", "coproc", "{", "}", "[[", "]]",
];

#[test]
fn unicode_whitespace_stays_inside_assignment_words() {
    for space in UNICODE_SPACES {
        // Given
        let input = format!("NOTE=1{space}DXVK_ASYNC=1 %command%");
        // When
        let parsed = LaunchText::parse(&input);
        // Then
        assert_eq!(parsed.tokens().len(), 2, "{input:?}");
        assert_eq!(
            parsed.tokens()[0].kind,
            TokenKind::Assignment {
                key: "NOTE".into(),
                value: format!("1{space}DXVK_ASYNC=1"),
            }
        );
        assert_eq!(
            &input[parsed.tokens()[0].span.clone()],
            &input[..input.len() - 10]
        );
        assert!(
            parsed
                .tokens()
                .iter()
                .all(|token| parsed.recognized(token).is_none()),
            "{input:?}"
        );
    }
}

#[test]
fn nonempty_edit_preserves_the_whole_unknown_assignment() {
    for space in UNICODE_SPACES.iter().filter(|space| !space.is_control()) {
        // Given
        let input = format!("NOTE=1{space}DXVK_ASYNC=1 %command%");
        let target = LaunchTarget::new(std::path::Path::new("/steam"), "222", 123).unwrap();
        let snapshot = LaunchSnapshot::new(&target, b"profile", &input);
        // When
        let output = snapshot.rewrite(
            &snapshot,
            &[AssignmentEdit {
                key: "DXVK_ASYNC",
                value: Some("1"),
            }],
        );
        // Then
        assert_eq!(output, Ok(format!("DXVK_ASYNC='1' {input}")), "{input:?}");
    }
}

#[test]
fn embedded_placeholder_refuses_nonempty_public_edits() {
    for space in UNICODE_SPACES {
        // Given
        let input = format!("DXVK_ASYNC=0{space}%command%");
        let target = LaunchTarget::new(std::path::Path::new("/steam"), "222", 123).unwrap();
        let snapshot = LaunchSnapshot::new(&target, b"profile", &input);
        // When
        let output = snapshot.rewrite(
            &snapshot,
            &[AssignmentEdit {
                key: "DXVK_ASYNC",
                value: Some("1"),
            }],
        );
        // Then
        assert_eq!(output, Err(LaunchError::Placeholder), "{input:?}");
    }
}

#[test]
fn unquoted_controls_refuse_nonempty_public_edits() {
    for control in CONTROLS {
        for prefix in ["", "NOTE=1 ", "custom-wrapper "] {
            // Given
            let input = format!("{prefix}{control} %command%");
            let target = LaunchTarget::new(std::path::Path::new("/steam"), "222", 123).unwrap();
            let snapshot = LaunchSnapshot::new(&target, b"profile", &input);
            // When
            let output = snapshot.rewrite(
                &snapshot,
                &[AssignmentEdit {
                    key: "DXVK_ASYNC",
                    value: Some("1"),
                }],
            );
            // Then
            assert_eq!(output, Err(LaunchError::ShellSyntax), "{input:?}");
        }
    }
}

#[test]
fn quoted_or_escaped_control_words_remain_literal_wrappers() {
    for control in CONTROLS
        .iter()
        .filter(|control| !["[[", "]]"].contains(control))
    {
        for wrapper in [
            format!("'{control}'"),
            format!("\"{control}\""),
            format!("\\{control}"),
        ] {
            // Given
            let input = format!("{wrapper} %command%");
            let target = LaunchTarget::new(std::path::Path::new("/steam"), "222", 123).unwrap();
            let snapshot = LaunchSnapshot::new(&target, b"profile", &input);
            // When
            let output = snapshot.rewrite(
                &snapshot,
                &[AssignmentEdit {
                    key: "DXVK_ASYNC",
                    value: Some("1"),
                }],
            );
            // Then
            assert_eq!(output, Ok(format!("DXVK_ASYNC='1' {input}")), "{input:?}");
        }
    }
}

#[test]
fn suffix_control_names_remain_literal_arguments() {
    // Given
    let input = "NOTE=if %command% if ! then else fi for in do done while until time coproc";
    let target = LaunchTarget::new(std::path::Path::new("/steam"), "222", 123).unwrap();
    let snapshot = LaunchSnapshot::new(&target, b"profile", input);
    // When
    let output = snapshot.rewrite(
        &snapshot,
        &[AssignmentEdit {
            key: "DXVK_ASYNC",
            value: Some("1"),
        }],
    );
    // Then
    assert_eq!(output, Ok(format!("DXVK_ASYNC='1' {input}")));
}

#[test]
fn no_edit_retains_original_bytes_even_for_unsupported_grammar() {
    let cases = [
        "NOTE=1\u{a0}DXVK_ASYNC=1 %command%",
        "DXVK_ASYNC=0\u{a0}%command%",
        "if %command%",
        "! %command%",
        " \tNOTE='unfinished %command%\n",
        "DXVK_ASYNC=0\r%command%",
        "DXVK_ASYNC=0\u{b}%command%",
        "DXVK_ASYNC=0\u{c}%command%",
    ];
    for input in cases {
        // Given
        let target = LaunchTarget::new(std::path::Path::new("/steam"), "222", 123).unwrap();
        let snapshot = LaunchSnapshot::new(&target, b"profile", input);
        // When
        let output = snapshot.rewrite(&snapshot, &[]).unwrap();
        // Then
        assert_eq!(output.as_bytes(), input.as_bytes());
    }
}
