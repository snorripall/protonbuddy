use std::{
    fs,
    path::{Path, PathBuf},
};

// TempDir owns every test resource beneath the caller's exported TMPDIR.
pub fn root(path: &Path) -> PathBuf {
    fs::create_dir_all(path.join("steamapps/common")).unwrap();
    path.to_path_buf()
}
pub fn game(root: &Path, id: &str, name: &str) -> PathBuf {
    let install = root.join("steamapps/common").join(name);
    fs::create_dir_all(&install).unwrap();
    fs::write(
        root.join(format!("steamapps/appmanifest_{id}.acf")),
        format!(r#""AppState" {{ "appid" "{id}" "name" "{name}" "installdir" "{name}" }}"#),
    )
    .unwrap();
    install
}
pub fn registry(root: &Path, paths: &[&Path]) {
    let entries: String = paths
        .iter()
        .enumerate()
        .map(|(i, path)| {
            format!(
                r#""{i}" {{ "path" {} }}"#,
                serde_json::to_string(path).unwrap()
            )
        })
        .collect();
    fs::write(
        root.join("steamapps/libraryfolders.vdf"),
        format!(r#""libraryfolders" {{ {entries} }}"#),
    )
    .unwrap();
}
pub fn account(root: &Path, id: &str, value: &str) {
    let dir = root.join("userdata").join(id).join("config");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("localconfig.vdf"), format!(r#""UserLocalConfigStore" {{ "Software" {{ "Valve" {{ "Steam" {{ "apps" {{ "42" {{ "LaunchOptions" {} }} }} }} }} }} }}"#, serde_json::to_string(value).unwrap())).unwrap();
}
