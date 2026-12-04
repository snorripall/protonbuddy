use protonbuddy_lib::providers::battlenet::{parse_product_db, product_meta, resolve_windows_path};
use std::fs;
use std::path::PathBuf;

#[test]
fn fixture_product_db_lists_wowf_and_retail() {
    let bytes = fs::read("tests/fixtures/battlenet/product.db").expect("fixture present");
    let installs = parse_product_db(&bytes).expect("parse product.db");
    let wowf = installs
        .iter()
        .find(|install| install.uid == "wowf")
        .expect("wowf install");
    assert_eq!(wowf.install_path, "Z:/pb_fx/World of Warcraft");
    assert_eq!(wowf.flavor.as_deref(), Some("_forever_"));
    assert!(product_meta("wowf").is_some());
    assert!(product_meta("bna").is_none());
}

#[test]
fn dosdevices_z_maps_to_linux_root() {
    let dir = tempfile::tempdir().unwrap();
    let pfx = dir.path().join("pfx");
    let dos = pfx.join("dosdevices");
    fs::create_dir_all(&dos).unwrap();
    std::os::unix::fs::symlink("/", dos.join("z:")).unwrap();
    let resolved = resolve_windows_path(&pfx, r"Z:\pb_fx\World of Warcraft").unwrap();
    assert_eq!(resolved, PathBuf::from("/pb_fx/World of Warcraft"));
}

#[test]
fn provider_game_ids_are_stable() {
    let meta = product_meta("wowf").unwrap();
    assert_eq!(meta.display_name, "World of Warcraft Forever");
    let game = protonbuddy_lib::providers::ExternalGame {
        id: "battlenet:wowf".into(),
        provider: "battlenet".into(),
        name: meta.display_name.into(),
        install_path: PathBuf::from("/tmp/fixtures/battlenet/World of Warcraft"),
        exe_path: PathBuf::from("/tmp/fixtures/battlenet/World of Warcraft/_forever_/Wow.exe"),
        uid: "wowf".into(),
        prefix_steam_app_id: Some("4242424242".into()),
        compat_data: PathBuf::from("/tmp/fixtures/compat"),
    }
    .into_game();
    assert_eq!(game.id, "battlenet:wowf");
    assert_eq!(game.provider_id(), "battlenet");
    assert!(game.steam_app_id().is_none());
}
