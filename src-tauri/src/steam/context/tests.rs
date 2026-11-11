use super::*;
use crate::{
    settings::{AppSettings, PrefixOverride},
    steam::prefix::*,
};
use tempfile::TempDir;

mod consumers;
mod local_paths;
mod prefixes;
mod tools;

struct Fixture {
    _temp: TempDir,
    root: PathBuf,
    library: PathBuf,
    context: SteamContext,
}
impl Fixture {
    fn new() -> Self {
        let temp = TempDir::new().unwrap();
        let root = temp.path().join("steam");
        let library = temp.path().join("external disk");
        for dir in [&root, &library] {
            fs::create_dir_all(dir.join("steamapps/common")).unwrap();
        }
        fs::write(
            root.join("steamapps/libraryfolders.vdf"),
            format!(
                "\"libraryfolders\" {{ \"1\" {{ \"path\" \"{}\" }} }}",
                library.display()
            ),
        )
        .unwrap();
        fs::write(
            library.join("steamapps/appmanifest_42.acf"),
            r#""AppState" { "appid" "42" "name" "Example" "installdir" "Example" }"#,
        )
        .unwrap();
        let context = SteamContext::open(&root).unwrap();
        Self {
            _temp: temp,
            root,
            library,
            context,
        }
    }
    fn pfx(&self, name: &str) -> PathBuf {
        let path = self._temp.path().join(name).join("pfx");
        fs::create_dir_all(path.join("drive_c")).unwrap();
        path
    }
    fn launch(&self, text: &str) {
        let config = self.root.join("userdata/123/config");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("localconfig.vdf"), format!(
            "\"UserLocalConfigStore\" {{ \"Software\" {{ \"Valve\" {{ \"Steam\" {{ \"apps\" {{ \"42\" {{ \"LaunchOptions\" {} }} }} }} }} }} }}",
            serde_json::to_string(text).unwrap()
        )).unwrap();
    }
    fn resolve(&self, settings: &AppSettings) -> GamePrefixContext {
        self.context
            .prefix_context(
                PrefixRequest {
                    library: &self.context.libraries[1].id,
                    app_id: "42",
                    account: None,
                },
                settings,
            )
            .unwrap()
    }
    fn override_for(&self, pfx: PathBuf) -> PrefixOverride {
        PrefixOverride {
            installation: self.context.installation.clone(),
            library_root: self.library.clone(),
            app_id: "42".to_owned(),
            pfx,
        }
    }
}

#[test]
fn library_default_uses_the_actual_game_library_when_no_override_exists() {
    // Given a game only in an external library.
    let fixture = Fixture::new();
    let pfx = fixture.library.join("steamapps/compatdata/42/pfx");
    fs::create_dir_all(pfx.join("drive_c")).unwrap();
    // When the public resolver reads fresh context.
    let resolved = fixture.resolve(&AppSettings::default());
    // Then it reports a derived library prefix, not a guessed tool or observed runtime.
    assert_eq!(
        resolved.inspection,
        PrefixResolution::Located(PrefixLocation {
            path: pfx,
            source: PrefixSource::LibraryDefault,
            availability: PrefixAvailability::Available,
        })
    );
    assert!(!resolved.runtime_observed);
    assert!(matches!(resolved.selected_tool, SelectedTool::Unknown(_)));
}

#[test]
fn steam_declaration_is_a_compatdata_root_when_quoted_path_contains_spaces() {
    // Given a literal custom compatdata root in fresh account launch text.
    let fixture = Fixture::new();
    let pfx = fixture.pfx("custom data");
    fixture.launch(&format!(
        "STEAM_COMPAT_DATA_PATH='{}' %command%",
        pfx.parent().unwrap().display()
    ));
    // When the resolver parses the accepted lossless grammar.
    let resolved = fixture.resolve(&AppSettings::default());
    // Then pfx is appended once and the declaration retains its provenance.
    assert_eq!(
        resolved.declared_runtime,
        PrefixResolution::Located(PrefixLocation {
            path: pfx,
            source: PrefixSource::SteamCompatData,
            availability: PrefixAvailability::Available,
        })
    );
}

#[test]
fn local_override_preserves_conflicting_runtime_declaration_when_both_exist() {
    // Given distinct inspection and Steam-declared prefixes.
    let fixture = Fixture::new();
    let steam = fixture.pfx("steam data");
    let local = fixture.pfx("local");
    fixture.launch(&format!(
        "STEAM_COMPAT_DATA_PATH='{}' %command%",
        steam.parent().unwrap().display()
    ));
    let settings = AppSettings {
        prefix_overrides: vec![fixture.override_for(local.clone())],
        ..AppSettings::default()
    };
    // When inspection resolution applies precedence.
    let resolved = fixture.resolve(&settings);
    // Then only inspection changes; runtime provenance remains distinct.
    assert_eq!(resolved.inspection.available().unwrap().path, local);
    assert_eq!(resolved.declared_runtime.available().unwrap().path, steam);
    assert!(resolved.local_runtime_conflict);
    assert!(resolved.inspection_only_override);
}

#[test]
fn foreign_overrides_are_ignored_when_installation_changes() {
    // Given an override owned by another installation with the same app ID.
    let first = Fixture::new();
    let second = Fixture::new();
    let settings = AppSettings {
        prefix_overrides: vec![first.override_for(first.pfx("local"))],
        ..AppSettings::default()
    };
    // When the second installation resolves the game.
    let resolved = second.resolve(&settings);
    // Then a foreign pfx is never selected.
    assert!(!resolved.inspection_only_override);
    assert!(matches!(
        resolved.inspection,
        PrefixResolution::Located(PrefixLocation {
            source: PrefixSource::LibraryDefault,
            availability: PrefixAvailability::Missing,
            ..
        })
    ));
}
