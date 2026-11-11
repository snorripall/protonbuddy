use super::*;

#[test]
fn explicit_context_and_storage_ancestors_are_checked_without_fallback() {
    // Given unavailable or unsafe explicit stores.
    let fixture = Fixture::new();
    assert!(matches!(
        Vault::open(None, Some(&fixture.cache)),
        Err(UpscalingError::DataDirectoryUnavailable)
    ));
    assert!(matches!(
        Vault::open(Some(Path::new("relative")), Some(&fixture.cache)),
        Err(UpscalingError::UnsafePath)
    ));
    let store = fixture.vault();
    let object_directory = store.layout().data_root.join("objects");
    let retained = store.layout().data_root.join("retained-objects");
    fs::rename(&object_directory, &retained).unwrap();
    symlink(&fixture.game, &object_directory).unwrap();
    // When an existing store's managed directory is redirected.
    assert!(store.store_object(b"must-not-escape").is_err());
    assert!(Vault::open(Some(&fixture.data), Some(&fixture.cache)).is_err());
    // Then no object appears in the synthetic source or original directory.
    assert_eq!(fs::read_dir(&fixture.game).unwrap().count(), 0);
    assert_eq!(fs::read_dir(&retained).unwrap().count(), 0);
}

#[test]
fn metadata_and_lock_mutation_refuse_without_repair_and_release_on_drop() {
    // Given private stores and a held installation lock.
    let fixture = Fixture::new();
    fixture.write("nvngx_dlss.dll", b"O");
    let store = fixture.vault();
    let root = fixture.anchor();
    let held = store.installation(root.identity()).unwrap();
    assert!(matches!(
        store.installation(root.identity()),
        Err(UpscalingError::Conflict)
    ));
    let lock = store.layout().lock(root.identity());
    let old_identity = file_identity(&lock);
    fs::set_permissions(&lock, fs::Permissions::from_mode(0o644)).unwrap();
    // When same-inode unsafe chmod changes a held lock.
    assert!(held.manifest().is_err());
    assert!(store.installation(root.identity()).is_err());
    // Then nothing repairs foreign metadata and drop releases kernel authority.
    assert_eq!(file_identity(&lock), old_identity);
    assert_eq!(mode(&lock), 0o644);
    fs::set_permissions(&lock, fs::Permissions::from_mode(0o600)).unwrap();
    drop(held);
    let reacquired = store.installation(root.identity()).unwrap();
    assert!(reacquired.manifest().unwrap().is_none());
    drop(reacquired);
    for directory in [
        store.layout().data_root.clone(),
        store.layout().cache_root.clone(),
        store.layout().data_root.parent().unwrap().to_path_buf(),
    ] {
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(store.store_object(b"new").is_err());
        assert_eq!(mode(&directory), 0o755);
        fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    }
    assert_eq!(fs::read(fixture.game.join("nvngx_dlss.dll")).unwrap(), b"O");
}
