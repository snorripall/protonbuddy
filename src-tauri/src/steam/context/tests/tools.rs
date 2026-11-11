use super::*;

fn mapping(fixture: &Fixture, text: &str) {
    fs::create_dir_all(fixture.root.join("config")).unwrap();
    fs::write(fixture.root.join("config/config.vdf"), format!(
        "\"InstallConfigStore\" {{ \"Software\" {{ \"Valve\" {{ \"Steam\" {{ \"CompatToolMapping\" {{ {text} }} }} }} }} }}"
    )).unwrap();
}
fn tool(fixture: &Fixture, name: &str) -> PathBuf {
    let root = fixture.root.join("compatibilitytools.d").join(name);
    fs::create_dir_all(&root).unwrap();
    fs::write(
        root.join("compatibilitytool.vdf"),
        r#""compatibilitytools" {
        "compat_tools" { "fixture-proton" { "display_name" "Fixture Proton" "install_path" "." } }
    }"#,
    )
    .unwrap();
    fs::write(root.join("version"), "fixture-build-7\n").unwrap();
    root
}

#[test]
fn selected_tool_requires_actual_metadata_when_unique_mapping_exists() {
    // Given actual tool metadata and a fresh Steam mapping.
    let fixture = Fixture::new();
    let directory = tool(&fixture, "tool");
    mapping(&fixture, r#""42" { "name" "fixture-proton" }"#);
    // When the resolver reads the mapping and metadata.
    let resolved = fixture.resolve(&AppSettings::default());
    // Then both tool identity and version come from files, not a guessed Proton name.
    assert_eq!(
        resolved.selected_tool,
        SelectedTool::Selected {
            name: "fixture-proton".to_owned(),
            display_name: "Fixture Proton".to_owned(),
            directory,
            version: Some("fixture-build-7".to_owned()),
        }
    );
}

#[test]
fn tool_stays_unknown_when_metadata_is_missing_or_ambiguous() {
    // Given a mapped tool without metadata.
    let fixture = Fixture::new();
    mapping(&fixture, r#""42" { "name" "fixture-proton" }"#);
    // When resolution cannot find actual metadata.
    let resolved = fixture.resolve(&AppSettings::default());
    // Then no guessed version or directory is displayed.
    assert_eq!(
        resolved.selected_tool,
        SelectedTool::Unknown(ToolUnknown::MetadataUnavailable)
    );
}

#[test]
fn duplicate_tool_metadata_is_unknown_when_multiple_directories_match() {
    // Given two actual tools claiming the same selected identity.
    let fixture = Fixture::new();
    tool(&fixture, "first");
    tool(&fixture, "second");
    mapping(&fixture, r#""42" { "name" "fixture-proton" }"#);
    // When metadata resolution is ambiguous.
    let resolved = fixture.resolve(&AppSettings::default());
    // Then no first-directory selection occurs.
    assert_eq!(
        resolved.selected_tool,
        SelectedTool::Unknown(ToolUnknown::AmbiguousMetadata)
    );
}

#[test]
fn duplicate_mapping_is_unknown_when_steam_config_is_ambiguous() {
    // Given duplicate app mappings, which ordinary map deserialization would overwrite.
    let fixture = Fixture::new();
    tool(&fixture, "tool");
    mapping(
        &fixture,
        r#""42" { "name" "fixture-proton" } "42" { "name" "other" }"#,
    );
    // When fresh mapping metadata is decoded.
    let resolved = fixture.resolve(&AppSettings::default());
    // Then duplicate keys cannot select an arbitrary tool.
    assert!(matches!(resolved.selected_tool, SelectedTool::Unknown(_)));
}

#[test]
fn fresh_mapping_replaces_cached_authority_when_tool_selection_changes() {
    // Given an already observed context and a subsequently changed Steam mapping.
    let fixture = Fixture::new();
    tool(&fixture, "tool");
    mapping(&fixture, r#""42" { "name" "unavailable" }"#);
    // When resolution runs after the external change.
    let resolved = fixture.resolve(&AppSettings::default());
    // Then it uses the fresh value and does not infer the installed tool is selected.
    assert_eq!(
        resolved.selected_tool,
        SelectedTool::Unknown(ToolUnknown::MetadataUnavailable)
    );
}
