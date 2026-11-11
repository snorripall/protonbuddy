use crate::fixture::*;
use protonbuddy_lib::{
    benchmark::context::{SnapshotInput, snapshot},
    steam::{
        context::SteamContext,
        prefix::{PrefixRequest, SelectedTool},
    },
};
use std::{
    fs,
    os::unix::fs::{PermissionsExt, symlink},
    path::Path,
};

#[test]
fn normalized_xdg_storage_is_private_and_links_traversal_or_cwd_fallback_are_refused() {
    // Given
    let fixture = Sandbox::new("path-policy");
    let root = fixture.path.parent().unwrap().parent().unwrap();
    assert!(matches!(
        database_path(None, None),
        Err(StoreError::DataDirectoryUnavailable)
    ));
    assert!(matches!(
        database_path(None, Some(Path::new("relative"))),
        Err(StoreError::InvalidPath)
    ));
    assert!(matches!(
        database_path(None, Some(&root.join("../escape"))),
        Err(StoreError::InvalidPath)
    ));
    assert_eq!(database_path(None, Some(root)).unwrap(), fixture.path);
    assert_eq!(
        database_path(Some(root), None).unwrap(),
        root.join(".local/share/protonbuddy/protonbuddy.db")
    );
    let alias = root.join("linked-db");
    symlink(&fixture.path, &alias).unwrap();
    // When / Then
    assert!(matches!(
        BenchmarkStore::open(&alias),
        Err(StoreError::InvalidPath)
    ));
    let directory_alias = root.join("linked-directory");
    symlink(fixture.path.parent().unwrap(), &directory_alias).unwrap();
    assert!(matches!(
        BenchmarkStore::open(&directory_alias.join("another.db")),
        Err(StoreError::InvalidPath)
    ));
    let store =
        BenchmarkStore::open(&fixture.path.parent().unwrap().join("./protonbuddy.db")).unwrap();
    assert_eq!(
        fs::metadata(&fixture.path).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        fs::metadata(fixture.path.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o700
    );
    drop(store);
}

#[test]
fn actual_steam_snapshot_redacts_paths_and_unknown_launch_text_without_runtime_invention() {
    // Given: a private manifest/account, not an actual user's Steam installation.
    let fixture = Sandbox::new("snapshot-provenance");
    let root = fixture.path.parent().unwrap().join("steam-private-account");
    fs::create_dir_all(root.join("steamapps/common/Fixture")).unwrap();
    fs::create_dir_all(root.join("userdata/100/config")).unwrap();
    fs::write(
        root.join("steamapps/appmanifest_42.acf"),
        r#""AppState" { "appid" "42" "name" "Fixture" "installdir" "Fixture" "buildid" "123" }"#,
    )
    .unwrap();
    fs::write(root.join("userdata/100/config/localconfig.vdf"),
        r#""UserLocalConfigStore" { "Software" { "Valve" { "Steam" { "apps" { "42" { "LaunchOptions" "DXVK_ASYNC=1 PASSWORD=supersecret mangohud %command% --private-argument" } } } } } }"#).unwrap();
    let scan = SteamContext::open(&root).unwrap().scan(None).unwrap();
    let game = &scan.games[0];
    let prefix = scan
        .context
        .prefix_context(
            PrefixRequest {
                library: &game.library,
                app_id: "42",
                account: scan.account.as_ref(),
            },
            &Default::default(),
        )
        .unwrap();
    assert!(!prefix.runtime_observed);
    assert!(matches!(prefix.selected_tool, SelectedTool::Unknown(_)));
    // When
    let context = snapshot(SnapshotInput {
        context_id: ContextId("snapshot".into()),
        steam: &scan.context,
        game,
        prefix: Some(&prefix),
        observed_at_unix_ms: Some(1000),
    })
    .unwrap();
    // Then: source/available facts are retained but declarations never become execution facts.
    let json = serde_json::to_string(&context).unwrap();
    for secret in [
        "supersecret",
        "--private-argument",
        "steam-private-account",
        "userdata",
    ] {
        assert!(!json.contains(secret), "{json}");
    }
    assert!(context.declared.unknown_launch_redacted);
    assert_eq!(
        context
            .declared
            .unknown_launch_sha256
            .as_ref()
            .unwrap()
            .len(),
        64
    );
    assert_eq!(
        context.declared.recognized_launch_settings,
        [
            ("DXVK_ASYNC".into(), "1".into()),
            ("mangohud".into(), "1".into())
        ]
    );
    assert_eq!(context.observed.game_id.as_deref(), Some("42"));
    assert_eq!(context.observed.observed_at_unix_ms, Some(1000));
    assert!(context.observed.source.is_some());
    assert_eq!(context.observed.proton_tool, None);
    assert_eq!(context.observed.execution_gpu, None);
    assert_eq!(
        context.observed.frame_generation_runtime,
        RuntimeObservation::Unknown
    );
    assert_eq!(
        context.observed.upscaler_runtime,
        RuntimeObservation::Unknown
    );
    assert!(
        context
            .declared
            .prefixes
            .iter()
            .all(|prefix| prefix.redacted)
    );
    let mut store = fixture.open();
    let game_key = GameKey {
        installation_id: context.observed.installation_id.clone().unwrap(),
        app_id: "42".into(),
    };
    let mut run = run("snapshot");
    run.context_id = context.context_id.clone();
    let saved = store
        .import(RunImport {
            bytes: FRAME,
            source: CaptureSource {
                capture_id: run.capture_id.clone(),
                sampling: SamplingProvenance::Unknown,
            },
            game: &game_key,
            run: &run,
            context: &context,
        })
        .unwrap();
    assert_eq!(store.load_run(&run.run_id).unwrap().context, saved.context);
}
