use super::*;
use crate::models::{GameConfigurationToggles, LaunchSnapshot, LaunchTarget, RendererChoice};

mod boundaries;

#[test]
fn raw_spans_and_literals_when_quotes_escapes_wrappers_and_unicode() {
    // Given
    let input =
        "\tFOO=\"猫 {x} a\\\"b\\q\" BAR=two\\ words custom\\ wrapper %command%  --name='日本 {y}' ";
    // When
    let parsed = LaunchText::parse(input);
    // Then
    assert_eq!(parsed.issues(), []);
    assert_eq!(parsed.original().as_bytes(), input.as_bytes());
    assert_eq!(
        parsed.tokens()[0].kind,
        TokenKind::Assignment {
            key: "FOO".into(),
            value: "猫 {x} a\"b\\q".into(),
        }
    );
    assert_eq!(
        parsed.tokens()[1].kind,
        TokenKind::Assignment {
            key: "BAR".into(),
            value: "two words".into(),
        }
    );
    assert_eq!(
        parsed.tokens()[2].kind,
        TokenKind::Wrapper("custom wrapper".into())
    );
    assert_eq!(
        parsed.tokens()[4].kind,
        TokenKind::Argument("--name=日本 {y}".into())
    );
    let raw: Vec<_> = parsed
        .tokens()
        .iter()
        .map(|token| &input[token.span.clone()])
        .collect();
    assert_eq!(raw, super::super::launch_option_tokens(input));
}

#[test]
fn exact_recognition_when_embedded_lookalike_and_suffix_flags() {
    // Given
    let input = "NOTE='DXVK_ASYNC=1' DXVK_ASYNC_EXTRA=1 gamemoderunner %command% DXVK_ASYNC=1";
    // When
    let parsed = LaunchText::parse(input);
    let recognized: Vec<_> = parsed
        .tokens()
        .iter()
        .filter_map(|token| parsed.recognized(token))
        .collect();
    // Then
    assert!(recognized.is_empty());
    assert_eq!(parsed.issues(), []);
}

#[test]
fn actual_values_and_inapplicable_input_when_recognized() {
    // Given
    let input = "DXVK_ASYNC=0 PROTON_ENABLE_NVAPI='1' %command% --arg";
    let info = crate::models::SystemInfo {
        has_gamemode: false,
        has_mangohud: false,
        cpu_brand: String::new(),
        ram_total_bytes: 0,
        distro: "arch".into(),
        kernel_version: String::new(),
        gpu: None,
        gpu_vendor: None,
        gpu_driver: None,
        gpu_driver_version: None,
        compositor: None,
    };
    // When
    let breakdown = super::super::breakdown_launch_options(input, &info, "arch", 123);
    // Then
    assert_eq!(breakdown.len(), 3);
    assert_eq!(breakdown[0].value.as_deref(), Some("0"));
    assert_eq!(breakdown[1].name, "PROTON_ENABLE_NVAPI");
    assert!(!breakdown[1].is_applicable(&info, "arch", 123));
}

#[test]
fn rewrites_only_selected_span_when_values_contain_shell_literals() {
    // Given
    let input = "\tNOTE='猫 {x}'  DXVK_ASYNC=0 custom\\ wrapper %command%  --arg='DXVK_ASYNC=1' ";
    let target = LaunchTarget::new(std::path::Path::new("/steam"), "222", 123).unwrap();
    let before = LaunchSnapshot::new(&target, b"fresh config", input);
    let current = LaunchSnapshot::new(&target, b"fresh config", input);
    // When
    let output = before
        .rewrite(
            &current,
            &[AssignmentEdit {
                key: "DXVK_ASYNC",
                value: Some("it's $literal; `data`"),
            }],
        )
        .unwrap();
    // Then
    assert_eq!(
        output,
        "\tNOTE='猫 {x}'  DXVK_ASYNC='it'\\''s $literal; `data`' custom\\ wrapper %command%  --arg='DXVK_ASYNC=1' "
    );
    assert!(LaunchText::parse(&output).issues().is_empty());
}

#[test]
fn insertion_and_removal_when_unknown_text_is_retained() {
    // Given
    let parsed = LaunchText::parse("UNKNOWN='two words'\tDXVK_ASYNC=1  wrapper %command% --tail");
    // When
    let output = parsed
        .rewrite(&[
            AssignmentEdit {
                key: "DXVK_ASYNC",
                value: None,
            },
            AssignmentEdit {
                key: "PROTON_NO_ESYNC",
                value: Some("0"),
            },
        ])
        .unwrap();
    // Then
    assert_eq!(
        output,
        "PROTON_NO_ESYNC='0' UNKNOWN='two words'\t  wrapper %command% --tail"
    );
}

#[test]
fn malformed_input_is_readable_but_blocks_nonempty_edits() {
    // Given
    let cases = [
        (
            "DXVK_ASYNC=1 DXVK_ASYNC=0 %command%",
            LaunchError::DuplicateAssignment,
        ),
        ("FOO=1 FOO=2 %command%", LaunchError::DuplicateAssignment),
        ("FOO='unfinished %command%", LaunchError::Placeholder),
        ("FOO=\"unfinished %command%", LaunchError::Placeholder),
        ("%command% trailing\\", LaunchError::Quoting),
        ("gamemoderun FOO=1 %command%", LaunchError::AssignmentOrder),
        ("DXVK_ASYNC=1", LaunchError::Placeholder),
        ("%command% %command%", LaunchError::Placeholder),
        ("%COMMAND%", LaunchError::Placeholder),
        ("'%command%'", LaunchError::Placeholder),
        ("NOTE='%command%' %command%", LaunchError::Placeholder),
        ("%command%; echo data", LaunchError::Placeholder),
        ("FOO=$(data) %command%", LaunchError::ShellSyntax),
        ("FOO=\"${data}\" %command%", LaunchError::ShellSyntax),
        ("FOO=`data` %command%", LaunchError::ShellSyntax),
        ("%command% && data", LaunchError::ShellSyntax),
        ("%command% | data", LaunchError::ShellSyntax),
        ("%command% > file", LaunchError::ShellSyntax),
        ("%command% #comment", LaunchError::ShellSyntax),
        ("%command%\nnext", LaunchError::ShellSyntax),
        ("%command% \0", LaunchError::ShellSyntax),
        ("%command% {unquoted}", LaunchError::ShellSyntax),
        ("%command% *.dll", LaunchError::ShellSyntax),
    ];
    for (input, issue) in cases {
        let parsed = LaunchText::parse(input);
        // When
        let edited = parsed.rewrite(&[AssignmentEdit {
            key: "DXVK_ASYNC",
            value: Some("1"),
        }]);
        // Then
        assert!(
            parsed.issues().contains(&issue),
            "{input:?}: {:?}",
            parsed.issues()
        );
        assert!(edited.is_err(), "{input:?}");
        assert_eq!(parsed.rewrite(&[]).unwrap().as_bytes(), input.as_bytes());
        assert_eq!(parsed.original(), input);
    }
}

#[test]
fn invalid_delta_cannot_inject_an_assignment_or_shell_control() {
    // Given
    let parsed = LaunchText::parse("%command%");
    let cases = [
        vec![AssignmentEdit {
            key: "BAD;KEY",
            value: Some("1"),
        }],
        vec![AssignmentEdit {
            key: "FOO",
            value: Some("a\nb"),
        }],
        vec![
            AssignmentEdit {
                key: "FOO",
                value: Some("1"),
            },
            AssignmentEdit {
                key: "FOO",
                value: Some("2"),
            },
        ],
    ];
    for edits in cases {
        // When
        let output = parsed.rewrite(&edits);
        // Then
        assert_eq!(output, Err(LaunchError::InvalidEdit));
    }
}

#[test]
fn stale_revision_account_installation_app_or_text_refuses_rewrite() {
    // Given
    let target = LaunchTarget::new(std::path::Path::new("/steam"), "222", 123).unwrap();
    let other_user = LaunchTarget::new(std::path::Path::new("/steam"), "111", 123).unwrap();
    let other_root = LaunchTarget::new(std::path::Path::new("/other"), "222", 123).unwrap();
    let other_app = LaunchTarget::new(std::path::Path::new("/steam"), "222", 456).unwrap();
    let before = LaunchSnapshot::new(&target, b"revision one", "%command%");
    let cases = [
        LaunchSnapshot::new(&target, b"revision two", "%command%"),
        LaunchSnapshot::new(&other_user, b"revision one", "%command%"),
        LaunchSnapshot::new(&other_root, b"revision one", "%command%"),
        LaunchSnapshot::new(&other_app, b"revision one", "%command%"),
        LaunchSnapshot::new(&target, b"revision one", "FOO=1 %command%"),
    ];
    for current in cases {
        // When
        let output = before.rewrite(
            &current,
            &[AssignmentEdit {
                key: "DXVK_ASYNC",
                value: Some("1"),
            }],
        );
        // Then
        assert_eq!(output, Err(LaunchError::Stale));
    }
}

#[test]
fn legacy_renderer_booleans_require_an_unambiguous_choice() {
    // Given
    let cases = [
        (false, false, Ok(RendererChoice::Unset)),
        (true, false, Ok(RendererChoice::Dxvk)),
        (false, true, Ok(RendererChoice::WineD3d)),
        (true, true, Err(LaunchError::RendererConflict)),
    ];
    for (force_vulkan, force_opengl, expected) in cases {
        let toggles = GameConfigurationToggles {
            force_vulkan,
            force_opengl,
            ..Default::default()
        };
        // When
        let result = toggles.renderer();
        // Then
        assert_eq!(result, expected);
    }
}
