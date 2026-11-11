use super::*;
use std::os::fd::AsRawFd;

#[test]
fn whole_root_and_internal_links_preserve_entry_paths_without_cycles() {
    // Given a legitimate whole-root link, an internal directory cycle and DLL link.
    let fixture = TempDir::new().unwrap();
    let root = fixture.path().join("game");
    fs::create_dir_all(root.join("bin")).unwrap();
    fs::create_dir(root.join("links")).unwrap();
    fs::write(root.join("bin/nvngx_dlss.dll"), common::versioned_dll(true)).unwrap();
    symlink(&root, fixture.path().join("whole")).unwrap();
    symlink(root.join("bin"), root.join("directory-alias")).unwrap();
    symlink(&root, root.join("bin/cycle")).unwrap();
    symlink("../bin/nvngx_dlss.dll", root.join("links/NVNGX_DLSS.DLL")).unwrap();

    // When discovery starts at the linked installation root.
    let result = inspect::scan(&fixture.path().join("whole"));

    // Then directory aliases do not duplicate traversal; DLL link entries remain distinct.
    assert_eq!(result.inventory.scan, ScanCompleteness::Complete);
    let paths: Vec<_> = result
        .inventory
        .libraries
        .iter()
        .map(|row| row.relative_display_path.as_str())
        .collect();
    assert_eq!(paths, ["bin/nvngx_dlss.dll", "links/NVNGX_DLSS.DLL"]);
    let linked = result.candidate(&result.inventory.libraries[1].id).unwrap();
    assert_eq!(
        linked.authority.relative_path.as_bytes(),
        b"links/NVNGX_DLSS.DLL"
    );
    assert_eq!(
        fs::read_link(root.join("links/NVNGX_DLSS.DLL")).unwrap(),
        Path::new("../bin/nvngx_dlss.dll")
    );
}

#[test]
fn external_dangling_and_special_entries_are_not_read_as_dlls() {
    // Given escaping/broken links, a directory named like a DLL and a FIFO.
    let fixture = TempDir::new().unwrap();
    let root = fixture.path().join("game");
    let outside = fixture.path().join("outside");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&outside).unwrap();
    fs::write(
        outside.join("amd_fidelityfx_dx12.dll"),
        common::versioned_dll(true),
    )
    .unwrap();
    symlink(
        outside.join("amd_fidelityfx_dx12.dll"),
        root.join("amd_fidelityfx_dx12.dll"),
    )
    .unwrap();
    symlink(&outside, root.join("external-directory")).unwrap();
    symlink("missing", root.join("nvngx_dlss.dll")).unwrap();
    fs::create_dir(root.join("nvngx_dlssg.dll")).unwrap();
    rustix::fs::mkfifoat(
        rustix::fs::CWD,
        root.join("nvngx_dlssd.dll"),
        rustix::fs::Mode::RUSR,
    )
    .unwrap();

    // When the fixture is inspected.
    let result = inspect::scan(&root);

    // Then no external/special bytes are used and incomplete absence stays explicit.
    assert_eq!(result.inventory.scan, ScanCompleteness::Partial);
    assert_eq!(result.dlss().scan, DlssScanStatus::Partial);
    assert!(result.inventory.libraries.is_empty());
    assert_eq!(result.inventory.embedded_fsr, EmbeddedFsr::Unknown);
}

#[test]
fn non_utf8_display_collisions_keep_distinct_lossless_authority() {
    // Given two raw directory names with the same lossy UTF-8 display.
    let root = TempDir::new().unwrap();
    for byte in [0xfe, 0xff] {
        let directory = root.path().join(std::ffi::OsStr::from_bytes(&[byte]));
        fs::create_dir(&directory).unwrap();
        fs::write(
            directory.join("nvngx_dlss.dll"),
            common::versioned_dll(true),
        )
        .unwrap();
    }

    // When discovery projects display-only strings.
    let result = inspect::scan(root.path());

    // Then IDs and private paths stay different even though public strings collide.
    assert_eq!(result.inventory.scan, ScanCompleteness::Complete);
    let rows = &result.inventory.libraries;
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].relative_display_path, rows[1].relative_display_path);
    assert_ne!(rows[0].id, rows[1].id);
    let a = result
        .candidate(&rows[0].id)
        .unwrap()
        .authority
        .relative_path
        .as_bytes();
    let b = result
        .candidate(&rows[1].id)
        .unwrap()
        .authority
        .relative_path
        .as_bytes();
    assert_ne!(a, b);
    assert!([a[0], b[0]].contains(&0xfe));
    assert!([a[0], b[0]].contains(&0xff));
    let public = serde_json::to_value(&result.inventory).unwrap();
    assert!(public.get("authority").is_none());
}

#[test]
fn unreadable_directories_produce_partial_not_conclusive_absence() {
    // Given an inaccessible subtree in an otherwise readable installation.
    let root = TempDir::new().unwrap();
    let locked = root.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(
        locked.join("amd_fidelityfx_dx12.dll"),
        common::versioned_dll(true),
    )
    .unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o0)).unwrap();

    // When the directory cannot be traversed by the test user's permissions.
    let result = inspect::scan(root.path());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).unwrap();

    // Then the missing inventory is not a supported/absent claim.
    assert_eq!(result.inventory.scan, ScanCompleteness::Partial);
    assert!(result.inventory.libraries.is_empty());
}

#[test]
fn matching_special_entries_never_produce_complete_inventory() {
    // Given a valid root DLL and one independently ineligible matching entry.
    for (name, legacy) in [
        ("nvngx_dlss.dll", true),
        ("NVNGX_DLSSG.DLL", true),
        ("amd_fidelityfx_dx12.dll", false),
    ] {
        for kind in [
            "socket",
            "fifo",
            "directory",
            "directory-link",
            "device-link",
        ] {
            let root = TempDir::new().unwrap();
            let bytes = common::versioned_dll(true);
            fs::write(root.path().join("nvngx_dlss.dll"), &bytes).unwrap();
            fs::create_dir(root.path().join("Development")).unwrap();
            let path = root.path().join("Development").join(name);
            let listener = match kind {
                "socket" => {
                    let parent = fs::File::open(root.path().join("Development")).unwrap();
                    let address = format!("/proc/self/fd/{}/{name}", parent.as_raw_fd());
                    Some(std::os::unix::net::UnixListener::bind(address).unwrap())
                }
                "fifo" => {
                    rustix::fs::mkfifoat(rustix::fs::CWD, &path, rustix::fs::Mode::RUSR).unwrap();
                    None
                }
                "directory" => {
                    fs::create_dir(&path).unwrap();
                    fs::write(path.join("nvngx_dlssd.dll"), &bytes).unwrap();
                    None
                }
                "directory-link" => {
                    fs::create_dir(root.path().join("assets")).unwrap();
                    symlink("../assets", &path).unwrap();
                    None
                }
                "device-link" => {
                    symlink("/dev/null", &path).unwrap();
                    None
                }
                _ => unreachable!(),
            };
            // When the existing single walker inspects the real filesystem.
            let result = inspect::scan(root.path());
            // Then no special match or contained DLL silently authorizes a narrowed set.
            assert_eq!(
                result.inventory.scan,
                ScanCompleteness::Partial,
                "{kind} {name}"
            );
            assert_eq!(result.inventory.libraries.len(), 1, "{kind} {name}");
            assert!(!result.inventory.issues.is_empty());
            let expected = if legacy || kind == "device-link" {
                DlssScanStatus::Partial
            } else {
                DlssScanStatus::Complete
            };
            assert_eq!(result.dlss().scan, expected, "{kind} {name}");
            assert_eq!(fs::read(root.path().join("nvngx_dlss.dll")).unwrap(), bytes);
            drop(listener);
        }
    }
}

#[test]
fn nonmatching_socket_does_not_make_valid_discovery_incomplete() {
    // Given valid bytes and an ordinary unrelated socket.
    let root = TempDir::new().unwrap();
    let bytes = common::versioned_dll(true);
    fs::write(root.path().join("nvngx_dlss.dll"), &bytes).unwrap();
    let parent = fs::File::open(root.path()).unwrap();
    let address = format!("/proc/self/fd/{}/junk.sock", parent.as_raw_fd());
    let listener = std::os::unix::net::UnixListener::bind(address).unwrap();
    // When discovery walks the same root without opening the socket.
    let result = inspect::scan(root.path());
    // Then unrelated junk does not block the measured DLL or alter its bytes.
    assert_eq!(result.inventory.scan, ScanCompleteness::Complete);
    assert_eq!(result.inventory.libraries.len(), 1);
    assert_eq!(result.dlss().scan, DlssScanStatus::Complete);
    assert_eq!(fs::read(root.path().join("nvngx_dlss.dll")).unwrap(), bytes);
    drop(listener);
}
