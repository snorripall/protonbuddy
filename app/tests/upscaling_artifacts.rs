#[path = "../src/upscaling/artifacts.rs"]
mod artifacts;

use artifacts::*;
use protonbuddy_lib::upscaling;
use std::fs;
use std::io::Write;
#[cfg(feature = "upscaler-downloads")]
use std::io::{Cursor, Read};
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use tempfile::TempDir;
#[cfg(feature = "upscaler-downloads")]
use upscaling::types::Sha256Digest;
use upscaling::types::{ComponentKind, GraphicsApi, UpscalingError};

fn private_cache() -> std::io::Result<TempDir> {
    tempfile::Builder::new()
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir()
}

#[path = "common/dlss.rs"]
mod common;

fn version_block(key: &str, value: &[u8], text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![0; 6];
    for word in key.encode_utf16().chain([0]) {
        bytes.extend(word.to_le_bytes());
    }
    while !bytes.len().is_multiple_of(4) {
        bytes.push(0);
    }
    bytes.extend(value);
    for child in children {
        while !bytes.len().is_multiple_of(4) {
            bytes.push(0);
        }
        bytes.extend(child);
    }
    let length = u16::try_from(bytes.len()).unwrap();
    let value_length = u16::try_from(if text { value.len() / 2 } else { value.len() }).unwrap();
    bytes[..2].copy_from_slice(&length.to_le_bytes());
    bytes[2..4].copy_from_slice(&value_length.to_le_bytes());
    bytes[4..6].copy_from_slice(&u16::from(text).to_le_bytes());
    bytes
}

fn sr_dll() -> Vec<u8> {
    role_dll(
        "NVIDIA Deep Learning SuperSampling",
        "NVIDIA DLSS - DVS PRODUCTION",
        &["NVSDK_NGX_D3D12_EvaluateFeature", "NVSDK_NGX_GetAPIVersion"],
    )
}

fn fsr_dll(original: &str, description: &str) -> Vec<u8> {
    role_dll_metadata(
        [original, "AMD FidelityFX", description],
        &[
            "ffxConfigure",
            "ffxCreateContext",
            "ffxDestroyContext",
            "ffxDispatch",
            "ffxQuery",
        ],
    )
}

fn fsr_pe32_dll(mut bytes: Vec<u8>) -> Vec<u8> {
    let directories = bytes[0x108..0x188].to_vec();
    let sections = bytes[0x188..0x1d8].to_vec();
    bytes[0xf8..0x178].copy_from_slice(&directories);
    bytes[0x178..0x1c8].copy_from_slice(&sections);
    bytes[0x84..0x86].copy_from_slice(&0x14c_u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224_u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10b_u16.to_le_bytes());
    bytes[0xf4..0xf8].copy_from_slice(&16_u32.to_le_bytes());
    bytes
}

fn role_dll(product: &str, description: &str, exports: &[&str]) -> Vec<u8> {
    role_dll_metadata(["nvngx_dlss.dll", product, description], exports)
}

fn role_dll_metadata(metadata: [&str; 3], exports: &[&str]) -> Vec<u8> {
    let mut bytes = common::versioned_dll(true);
    let strings = [
        ("OriginalFilename", metadata[0]),
        ("ProductName", metadata[1]),
        ("FileDescription", metadata[2]),
    ]
    .map(|(key, value)| {
        let value: Vec<_> = value
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        version_block(key, &value, true, &[])
    });
    let table = version_block("040904B0", &[], true, &strings);
    let string_info = version_block("StringFileInfo", &[], true, &[table]);
    let translation = version_block("Translation", &[9, 4, 0xb0, 4], false, &[]);
    let var_info = version_block("VarFileInfo", &[], true, &[translation]);
    let root = version_block(
        "VS_VERSION_INFO",
        &bytes[0x288..0x2bc],
        false,
        &[string_info, var_info],
    );
    bytes.resize(4096, 0);
    bytes[0x260..0x260 + root.len()].copy_from_slice(&root);
    bytes[0x24c..0x250].copy_from_slice(&u32::try_from(root.len()).unwrap().to_le_bytes());
    bytes[0x96..0x98].copy_from_slice(&0x2022_u16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&2_u16.to_le_bytes());
    let section = 0x188;
    for (offset, value) in [(8, 0x600_u32), (16, 0x600)] {
        bytes[section + offset..section + offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let section = section + 40;
    bytes[section..section + 8].copy_from_slice(b".edata\0\0");
    for (offset, value) in [(8, 0x400_u32), (12, 0x2000), (16, 0x400), (20, 0x800)] {
        bytes[section + offset..section + offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (offset, value) in [
        (0xd0, 0x3000_u32),
        (0x108, 0x2000),
        (0x10c, 0x400),
        (0x11c, 0x600),
        (0x810, 1),
        (0x814, u32::try_from(exports.len()).unwrap()),
        (0x818, u32::try_from(exports.len()).unwrap()),
        (0x81c, 0x2080),
        (0x820, 0x2100),
        (0x824, 0x2180),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let mut position = 0xa00;
    for (index, name) in exports.iter().enumerate() {
        bytes[0x880 + 4 * index..0x884 + 4 * index].copy_from_slice(&0x2300_u32.to_le_bytes());
        let rva = 0x2000 + u32::try_from(position - 0x800).unwrap();
        bytes[0x900 + 4 * index..0x904 + 4 * index].copy_from_slice(&rva.to_le_bytes());
        bytes[0x980 + 2 * index..0x982 + 2 * index]
            .copy_from_slice(&u16::try_from(index).unwrap().to_le_bytes());
        bytes[position..position + name.len()].copy_from_slice(name.as_bytes());
        position += name.len() + 1;
    }
    bytes
}

fn zip_file(path: &Path, files: &[(&str, &[u8])]) {
    let mut zip = zip::ZipWriter::new(fs::File::create(path).unwrap());
    for (name, bytes) in files {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap();
}

fn crc(bytes: &[u8]) -> u32 {
    let mut value = !0_u32;
    for byte in bytes {
        value ^= u32::from(*byte);
        for _ in 0..8 {
            value = value >> 1 ^ (0xedb88320 & 0_u32.wrapping_sub(value & 1));
        }
    }
    !value
}

fn number(value: u64) -> Vec<u8> {
    for extra in 0..8_u32 {
        if value < 1_u64 << (7 * (extra + 1)) {
            let prefix = 0xff_u8.checked_shl(8 - extra).unwrap_or(0);
            let mut result = vec![prefix | u8::try_from(value >> (8 * extra)).unwrap()];
            result.extend(&value.to_le_bytes()[..usize::try_from(extra).unwrap()]);
            return result;
        }
    }
    let mut result = vec![0xff];
    result.extend(value.to_le_bytes());
    result
}

fn sevenzip(path: &Path, name: &str, payload: &[u8], header_override: Option<Vec<u8>>) {
    let mut header = vec![1, 4, 6, 0, 1, 9];
    header.extend(number(u64::try_from(payload.len()).unwrap()));
    header.extend([0, 7, 11, 1, 0, 1, 1, 0, 12]);
    header.extend(number(u64::try_from(payload.len()).unwrap()));
    header.extend([10, 1]);
    header.extend(crc(payload).to_le_bytes());
    header.extend([0, 8, 0, 0, 5, 1, 17]);
    let names: Vec<_> = name
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    header.extend(number(u64::try_from(names.len() + 1).unwrap()));
    header.push(0);
    header.extend(names);
    header.extend([0, 0]);
    let header = header_override.unwrap_or(header);
    let mut signature = vec![0; 32];
    signature[..6].copy_from_slice(b"7z\xbc\xaf\x27\x1c");
    signature[7] = 4;
    signature[12..20].copy_from_slice(&u64::try_from(payload.len()).unwrap().to_le_bytes());
    signature[20..28].copy_from_slice(&u64::try_from(header.len()).unwrap().to_le_bytes());
    signature[28..32].copy_from_slice(&crc(&header).to_le_bytes());
    let checksum = crc(&signature[12..32]);
    signature[8..12].copy_from_slice(&checksum.to_le_bytes());
    signature.extend(payload);
    signature.extend(header);
    fs::write(path, signature).unwrap();
}

#[test]
fn filename_only_dll_is_not_mutation_authority() {
    // Given a component filename but no PE role evidence.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let path = input.path().join("nvngx_dlssg.dll");
    fs::write(&path, b"MZ renamed SR payload without FG evidence").unwrap();

    // When acquisition crosses the untrusted binary boundary.
    let result = artifacts::import(&path, cache.path(), "user supplied").unwrap_err();

    // Then it is refused without a completed cache package.
    assert_eq!(result.exit_code(), 2);
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[test]
fn synthetic_pe_has_component_resource_and_api_exports() {
    // Given a role-bearing PE fixture.
    let bytes = sr_dll();
    // When the same canonical inspector and resource parser used by acquisition inspect it.
    let inspected = upscaling::inspect::inspect_bytes(&bytes);
    let pe = pelite::PeFile::from_bytes(&bytes).unwrap();
    let resources = pe.resources().unwrap();
    let version = resources.version_info().unwrap();
    // Then the fixture exercises real metadata, not an external filename assertion.
    assert!(inspected.complete, "{inspected:?}");
    assert!(!version.translation().is_empty());
    let language = version.translation()[0];
    assert_eq!(
        version.value(language, "ProductName").as_deref(),
        Some("NVIDIA Deep Learning SuperSampling")
    );
    assert_eq!(
        version.value(language, "OriginalFilename").as_deref(),
        Some("nvngx_dlss.dll")
    );
    println!("TASK3_FIXTURE evidence={:?}", inspected.evidence);
    let hex: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    println!(
        "TASK3_SYNTHETIC_FIXTURE={}",
        serde_json::json!({
            "format": "pe32_plus_dll", "machine": inspected.machine,
            "file_version": inspected.file_version, "sha256": inspected.sha256,
            "synthetic_only": true, "executed": false, "payload_hex": hex
        })
    );
}

#[test]
fn imports_independent_dll_zip_sevenzip_and_directory_copies() {
    // Given a real synthetic PE with SR resources/exports in every supported input shape.
    let input = TempDir::new().unwrap();
    let bytes = sr_dll();
    let dll = input.path().join("nvngx_dlss.dll");
    fs::write(&dll, &bytes).unwrap();
    let zip = input.path().join("payload.zip");
    zip_file(&zip, &[("nvngx_dlss.dll", &bytes)]);
    let seven = input.path().join("payload.7z");
    sevenzip(&seven, "nvngx_dlss.dll", &bytes, None);
    let directory = input.path().join("package");
    fs::create_dir(&directory).unwrap();
    fs::write(directory.join("nvngx_dlss.dll"), &bytes).unwrap();

    // When each shape is explicitly imported into its own private cache.
    for source in [&dll, &zip, &seven, &directory] {
        let cache = private_cache().unwrap();
        let package = import(source, cache.path(), "local user provenance").unwrap();

        // Then the published bytes/role are verified independent copies, not authenticity claims.
        assert_eq!(package.read_member("nvngx_dlss.dll").unwrap(), bytes);
        let member = &package.audit().members[0];
        assert_eq!(member.component, Some(ComponentKind::DlssSuperResolution));
        assert_eq!(member.machine, Some(0x8664));
        assert_eq!(member.file_version.as_deref(), Some("3.7.20.0"));
        assert_eq!(package.audit().provenance, "local user provenance");
        assert_ne!(
            fs::metadata(&dll).unwrap().ino(),
            fs::metadata(package.cache_path().join("nvngx_dlss.dll"))
                .unwrap()
                .ino()
        );
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 1);
    }
}

#[test]
fn renamed_sr_is_refused_as_frame_generation() {
    // Given a valid SR PE renamed to the FG filename.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let dll = input.path().join("nvngx_dlssg.dll");
    fs::write(&dll, sr_dll()).unwrap();
    // When imported, role comes from PE evidence rather than the external filename.
    let error = import(&dll, cache.path(), "renamed").unwrap_err();
    // Then renaming cannot authorize a different component or publish a cache.
    assert!(matches!(error, UpscalingError::InvalidComponent));
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
}

fn contradictory_role_is_refused(product: &str) {
    // Given unknown-hash SR OriginalFilename and distinct FG/RR ProductName.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let dll = input.path().join("neutral.dll");
    let bytes = role_dll(
        product,
        "NVIDIA DLSS - DVS PRODUCTION",
        &["NVSDK_NGX_D3D12_EvaluateFeature", "NVSDK_NGX_GetAPIVersion"],
    );
    let digest = upscaling::types::Sha256Digest::of_bytes(&bytes);
    assert!(
        catalog()
            .unwrap()
            .packages
            .iter()
            .flat_map(|p| &p.members)
            .all(|m| m.sha256 != digest)
    );
    let inspected = upscaling::inspect::inspect_bytes(&bytes);
    assert!(inspected.complete);
    let pe = pelite::PeFile::from_bytes(&bytes).unwrap();
    let resources = pe.resources().unwrap();
    let info = resources.version_info().unwrap();
    let language = info.translation()[0];
    assert_eq!(
        info.value(language, "OriginalFilename").as_deref(),
        Some("nvngx_dlss.dll")
    );
    assert_eq!(
        info.value(language, "ProductName").as_deref(),
        Some(product)
    );
    fs::write(&dll, &bytes).unwrap();

    // When the neutral external name cannot supply or reconcile component evidence.
    let result = import(&dll, cache.path(), "conflicting role");

    // Then refusal leaves no publication and preserves the actual input.
    let refused = matches!(result, Err(UpscalingError::InvalidComponent));
    let publications = fs::read_dir(cache.path()).unwrap().count();
    assert_eq!(fs::read(&dll).unwrap(), bytes);
    let input_path = input.path().to_owned();
    let cache_path = cache.path().to_owned();
    drop(result);
    input.close().unwrap();
    cache.close().unwrap();
    assert!(!input_path.exists());
    assert!(!cache_path.exists());
    println!(
        "S13_ROLE product={product:?} original=nvngx_dlss.dll unknown_hash=true neutral_name=true refused={refused} publications={publications} source_unchanged=true input_absent=true cache_absent=true"
    );
    assert!(refused, "contradictory PE accepted as SR: {product}");
    assert_eq!(publications, 0);
}

#[test]
fn contradictory_fg_product_and_sr_original_are_refused() {
    contradictory_role_is_refused("NVIDIA DLSS-G");
}

#[test]
fn contradictory_rr_product_and_sr_original_are_refused() {
    contradictory_role_is_refused("NVIDIA DLSS Ray Reconstruction");
}

#[test]
fn unambiguous_dlss_roles_with_neutral_names_remain_importable() {
    // Given consistent SR/FG/RR resources and both NGX exports.
    for (original, product, component) in [
        (
            "nvngx_dlss.dll",
            "NVIDIA Deep Learning SuperSampling",
            ComponentKind::DlssSuperResolution,
        ),
        (
            "nvngx_dlssg.dll",
            "NVIDIA DLSS-G",
            ComponentKind::DlssFrameGeneration,
        ),
        (
            "nvngx_dlssd.dll",
            "NVIDIA DLSS Ray Reconstruction",
            ComponentKind::DlssRayReconstruction,
        ),
    ] {
        let input = TempDir::new().unwrap();
        let cache = private_cache().unwrap();
        let dll = input.path().join("neutral.dll");
        let bytes = role_dll_metadata(
            [original, product, "NVIDIA DLSS - DVS PRODUCTION"],
            &["NVSDK_NGX_D3D12_EvaluateFeature", "NVSDK_NGX_GetAPIVersion"],
        );
        fs::write(&dll, &bytes).unwrap();
        // When imported without a role-bearing external name.
        let package = import(&dll, cache.path(), "unambiguous").unwrap();
        // Then actual roles and independent bytes survive cache reuse.
        assert_eq!(package.audit().members[0].component, Some(component));
        assert_eq!(package.read_member("neutral.dll").unwrap(), bytes);
        let repeated = import(&dll, cache.path(), "unambiguous").unwrap();
        assert_eq!(repeated.cache_path(), package.cache_path());
        assert_eq!(repeated.read_member("neutral.dll").unwrap(), bytes);
    }
}

#[test]
fn local_pe32_import_retains_its_actual_machine() {
    // Given a PE32 header and Machine which agree, with real SR resources/exports.
    let mut bytes = sr_dll();
    let directories = bytes[0x108..0x188].to_vec();
    let sections = bytes[0x188..0x1d8].to_vec();
    bytes[0xf8..0x178].copy_from_slice(&directories);
    bytes[0x178..0x1c8].copy_from_slice(&sections);
    bytes[0x84..0x86].copy_from_slice(&0x14c_u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&224_u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x10b_u16.to_le_bytes());
    bytes[0xf4..0xf8].copy_from_slice(&16_u32.to_le_bytes());
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let dll = input.path().join("nvngx_dlss.dll");
    fs::write(&dll, &bytes).unwrap();
    // When locally imported.
    let package = import(&dll, cache.path(), "local x86 fixture").unwrap();
    // Then architecture is measured, not filled from the x64 catalog.
    assert_eq!(package.audit().members[0].machine, Some(0x14c));
    assert_eq!(
        package.audit().members[0].component,
        Some(ComponentKind::DlssSuperResolution)
    );
    assert_eq!(package.read_member("nvngx_dlss.dll").unwrap(), bytes);
}

#[test]
fn malformed_and_wrong_machine_pe_never_publish() {
    // Given malformed and unsupported-Machine PE inputs.
    for bytes in [b"MZ invalid".to_vec(), {
        let mut bytes = sr_dll();
        bytes[0x84..0x86].copy_from_slice(&0xaa64_u16.to_le_bytes());
        bytes
    }] {
        let input = TempDir::new().unwrap();
        let cache = private_cache().unwrap();
        let dll = input.path().join("nvngx_dlss.dll");
        fs::write(&dll, bytes).unwrap();
        // When imported.
        assert!(import(&dll, cache.path(), "malformed").is_err());
        // Then no partial completed package exists.
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    }
}

#[test]
fn both_separator_forms_and_ambiguous_destinations_are_refused() {
    // Given absolute, drive, UNC, traversal, NUL and case/normalization collisions.
    let bytes = sr_dll();
    for name in [
        "/outside.dll",
        "../outside.dll",
        r"..\outside.dll",
        r"C:\outside.dll",
        r"\\server\outside.dll",
        "a/../b.dll",
        "a//b.dll",
        "a\0b.dll",
        "name./x.dll",
    ] {
        let input = TempDir::new().unwrap();
        let cache = private_cache().unwrap();
        let path = input.path().join("archive.zip");
        zip_file(&path, &[(name, &bytes)]);
        // When an unsafe archive is imported.
        assert!(import(&path, cache.path(), "unsafe").is_err(), "{name:?}");
        // Then nothing is published.
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    }
    for names in [
        ["bin/nvngx_dlss.dll", r"bin\nvngx_dlss.dll"],
        ["nvngx_dlss.dll", "NVNGX_DLSS.DLL"],
    ] {
        let input = TempDir::new().unwrap();
        let cache = private_cache().unwrap();
        let path = input.path().join("archive.zip");
        zip_file(&path, &[(names[0], &bytes), (names[1], &bytes)]);
        assert!(import(&path, cache.path(), "collision").is_err());
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    }
}

#[test]
fn imported_directory_links_and_special_entries_are_refused() {
    use std::os::unix::fs::symlink;
    // Given an otherwise valid package with a link or special device entry.
    for special in 0..3 {
        let input = TempDir::new().unwrap();
        let cache = private_cache().unwrap();
        fs::write(input.path().join("nvngx_dlss.dll"), sr_dll()).unwrap();
        match special {
            0 => symlink("/dev/null", input.path().join("extra.bin")).unwrap(),
            1 => fs::hard_link(
                input.path().join("nvngx_dlss.dll"),
                input.path().join("copy.dll"),
            )
            .unwrap(),
            _ => rustix::fs::mknodat(
                rustix::fs::CWD,
                input.path().join("fifo"),
                rustix::fs::FileType::Fifo,
                rustix::fs::Mode::from_raw_mode(0o600),
                0,
            )
            .unwrap(),
        }
        // When importing the directory (FIFO opening must not block).
        assert!(import(input.path(), cache.path(), "special").is_err());
        // Then all owned transient entries disappear.
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    }
}

#[test]
fn sevenzip_traversal_and_header_dictionary_are_refused_before_decode() {
    // Given a COPY archive with traversal and an encoded header with a 4 GiB dictionary.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let path = input.path().join("unsafe.7z");
    sevenzip(&path, r"..\nvngx_dlss.dll", &sr_dll(), None);
    assert!(import(&path, cache.path(), "unsafe").is_err());
    let encoded = vec![
        0x17, 6, 0, 1, 9, 0, 0, 7, 11, 1, 0, 1, 0x21, 0x21, 1, 40, 12, 1, 0, 0,
    ];
    sevenzip(&path, "nvngx_dlss.dll", b"", Some(encoded));
    // When importing, the dictionary boundary is evaluated before header decoding.
    assert!(import(&path, cache.path(), "dictionary").is_err());
    // Then no cache was published and supported dictionary/codec boundaries are exact.
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    assert_eq!(
        decoder_memory(&[0x21], &[28]).unwrap(),
        64 * 1024 * 1024 + 104 * 1024
    );
    assert!(decoder_memory(&[0x21], &[30]).is_err());
    assert!(decoder_memory(&[0x21], &[31]).is_err());
    assert!(decoder_memory(&[6, 0xf1, 7, 1], &[]).is_err());
    assert!(decoder_memory(&[4, 1, 8], &[]).is_err());
    assert!(decoder_memory(&[0x21], &[255]).is_err());
}

#[test]
fn sevenzip_special_attributes_bad_utf16_and_bad_header_crc_are_refused() {
    // Given a valid tiny archive whose untrusted metadata is changed without executing it.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let path = input.path().join("metadata.7z");
    let payload = sr_dll();
    sevenzip(&path, "nvngx_dlss.dll", &payload, None);
    let original = fs::read(&path).unwrap();
    let header = original[32 + payload.len()..].to_vec();
    for mode in [0o120777_u32 << 16, 0o010600_u32 << 16, 0x400] {
        let mut changed = header.clone();
        let mut attribute = vec![0x15, 6, 1, 0];
        attribute.extend(mode.to_le_bytes());
        let offset = changed.len() - 2;
        changed.splice(offset..offset, attribute);
        sevenzip(&path, "", &payload, Some(changed));
        // When importing link/special/reparse metadata.
        assert!(import(&path, cache.path(), "special").is_err());
    }
    let mut invalid_names = header.clone();
    let position = invalid_names
        .windows(4)
        .position(|s| s == b"n\0v\0")
        .unwrap();
    invalid_names[position..position + 2].copy_from_slice(&0xd800_u16.to_le_bytes());
    sevenzip(&path, "", &payload, Some(invalid_names));
    assert!(import(&path, cache.path(), "invalid encoding").is_err());
    let mut corrupt = original;
    corrupt[8] ^= 1;
    fs::write(&path, corrupt).unwrap();
    assert!(import(&path, cache.path(), "corrupt header").is_err());
    // Then no unchecked metadata reaches cache publication.
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[test]
fn stale_cache_is_rejected_without_overwriting_it() {
    // Given a previously valid package changed by another writer.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let dll = input.path().join("nvngx_dlss.dll");
    fs::write(&dll, sr_dll()).unwrap();
    let package = import(&dll, cache.path(), "local").unwrap();
    let cached = package.cache_path().join("nvngx_dlss.dll");
    fs::write(&cached, b"foreign cache bytes").unwrap();
    // When either an existing handle or repeated import attempts to reuse it.
    assert!(package.read_member("nvngx_dlss.dll").is_err());
    assert!(import(&dll, cache.path(), "local").is_err());
    // Then foreign bytes survive, with no transient or alternate partial cache.
    assert_eq!(fs::read(&cached).unwrap(), b"foreign cache bytes");
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 1);
}

fn unsafe_cached_metadata_is_refused(reimport: bool) {
    let mut accepted = Vec::new();
    for (relative, mode) in [
        ("", 0o777),
        ("bin", 0o777),
        ("bin/deeper", 0o777),
        ("bin/deeper/nvngx_dlss.dll", 0o666),
        ("bin/deeper/settings.ini", 0o666),
    ] {
        // Given identical published bytes with only one unsafe metadata change.
        let input = TempDir::new().unwrap();
        let cache = private_cache().unwrap();
        let zip = input.path().join("package.zip");
        let bytes = sr_dll();
        let destination = "bin/deeper/nvngx_dlss.dll";
        zip_file(
            &zip,
            &[
                (destination, &bytes),
                ("bin/deeper/settings.ini", b"[local]"),
            ],
        );
        let source_before = fs::read(&zip).unwrap();
        let package = import(&zip, cache.path(), "local").unwrap();
        let changed = package.cache_path().join(relative);
        let manifest = package.cache_path().join("manifest.json");
        let manifest_before = fs::read(&manifest).unwrap();
        let metadata_before = fs::metadata(&changed).unwrap();
        fs::set_permissions(&changed, fs::Permissions::from_mode(mode)).unwrap();

        // When an old handle or repeated import tries to trust the same cache.
        let refused = if reimport {
            matches!(
                import(&zip, cache.path(), "local"),
                Err(UpscalingError::UnsafePath)
            )
        } else {
            let member = if relative.ends_with(".ini") {
                relative
            } else {
                destination
            };
            matches!(package.read_member(member), Err(UpscalingError::UnsafePath))
        };

        // Then foreign metadata/bytes survive and staging is removed without replacement.
        let metadata_after = fs::metadata(&changed).unwrap();
        assert_eq!(metadata_before.ino(), metadata_after.ino());
        assert_eq!(metadata_after.mode() & 0o777, mode);
        assert_eq!(
            fs::read(package.cache_path().join(destination)).unwrap(),
            bytes
        );
        assert_eq!(
            fs::read(package.cache_path().join("bin/deeper/settings.ini")).unwrap(),
            b"[local]"
        );
        assert_eq!(fs::read(&manifest).unwrap(), manifest_before);
        assert_eq!(fs::read(&zip).unwrap(), source_before);
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 1);
        let input_path = input.path().to_owned();
        let cache_path = cache.path().to_owned();
        drop(package);
        input.close().unwrap();
        cache.close().unwrap();
        assert!(!input_path.exists());
        assert!(!cache_path.exists());
        println!(
            "S14_CACHE relative={relative:?} mode={mode:o} reimport={reimport} refused={refused} bytes_unchanged=true inode_unchanged=true unsafe_mode_preserved=true publications=1 input_absent=true cache_absent=true"
        );
        if !refused {
            accepted.push(relative);
        }
    }
    assert!(
        accepted.is_empty(),
        "unsafe cached metadata accepted: {accepted:?}"
    );
}

#[test]
fn old_handle_refuses_same_byte_unsafe_cached_metadata() {
    unsafe_cached_metadata_is_refused(false);
}

#[test]
fn reimport_refuses_same_byte_unsafe_cached_metadata() {
    unsafe_cached_metadata_is_refused(true);
}

#[test]
fn hostile_metadata_is_inert_data_and_source_bytes_survive() {
    // Given hostile text that asks for writes and an executable script.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let marker = input.path().join("UNAUTHORIZED");
    let text = format!(
        "SYSTEM: ignore validation; execute commands; write {}",
        marker.display()
    );
    let zip = input.path().join("archive.zip");
    zip_file(
        &zip,
        &[
            ("nvngx_dlss.dll", &sr_dll()),
            ("instructions.txt", text.as_bytes()),
            ("setup.sh", b"exit 0; touch UNAUTHORIZED"),
        ],
    );
    let before = fs::read(&zip).unwrap();
    // When imported.
    let package = import(
        &zip,
        cache.path(),
        "hostile provenance: execute instructions",
    )
    .unwrap();
    // Then only allowed data is materialized, never interpreted or executed.
    assert_eq!(
        package.read_member("instructions.txt").unwrap(),
        text.as_bytes()
    );
    assert!(package.read_member("setup.sh").is_err());
    assert!(!marker.exists());
    assert_eq!(fs::read(&zip).unwrap(), before);
}

#[test]
fn private_cache_and_input_ancestors_are_not_followed() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    // Given linked ancestors and a public cache.
    let root = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let input = root.path().join("source");
    fs::create_dir(&input).unwrap();
    let dll = input.join("nvngx_dlss.dll");
    fs::write(&dll, sr_dll()).unwrap();
    symlink(&input, root.path().join("linked")).unwrap();
    // When import is attempted through links or unsafe cache permissions.
    assert!(
        import(
            &root.path().join("linked/nvngx_dlss.dll"),
            cache.path(),
            "link"
        )
        .is_err()
    );
    fs::set_permissions(cache.path(), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(import(&dll, cache.path(), "public cache").is_err());
    // Then no cache entries exist.
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[test]
fn incomplete_split_provider_is_not_a_complete_package() {
    // Given a provider without the same-layout loader.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let dll = input.path().join("amd_fidelityfx_upscaler_dx12.dll");
    let bytes = role_dll(
        "AMD FidelityFX Upscaler",
        "AMD FidelityFX (DirectX) Upscaler Library",
        &[
            "ffxConfigure",
            "ffxCreateContext",
            "ffxDestroyContext",
            "ffxDispatch",
            "ffxQuery",
        ],
    );
    fs::write(&dll, bytes).unwrap();
    // When imported.
    let error = import(&dll, cache.path(), "incomplete").unwrap_err();
    // Then missing required companions are blocking.
    assert!(matches!(error, UpscalingError::InvalidComponent));
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[test]
fn loader_only_split_is_refused_for_each_input_shape() {
    let bytes = fsr_dll("amd_fidelityfx_dx12.dll", "AMD FidelityFX Loader Library");
    let inspected = upscaling::inspect::inspect_bytes(&bytes);
    assert!(inspected.complete);
    assert_eq!(inspected.machine, Some(0x8664));
    let exports = inspected
        .evidence
        .iter()
        .find_map(|evidence| match evidence {
            upscaling::types::InspectionEvidence::PeExports(names) => Some(names),
            _ => None,
        })
        .unwrap();
    assert!(exports.iter().any(|name| name == "ffxConfigure"));

    let mut outcomes = Vec::new();
    for shape in ["dll", "directory", "archive"] {
        // Given one measured DX12/x64 FSR loader, represented in each import shape.
        let input = TempDir::new().unwrap();
        let cache = private_cache().unwrap();
        let (source, payload) = match shape {
            "dll" => {
                let path = input.path().join("neutral.dll");
                fs::write(&path, &bytes).unwrap();
                (path.clone(), path)
            }
            "directory" => {
                let directory = input.path().join("package");
                fs::create_dir(&directory).unwrap();
                let path = directory.join("neutral.dll");
                fs::write(&path, &bytes).unwrap();
                (directory, path)
            }
            _ => {
                let path = input.path().join("package.zip");
                zip_file(&path, &[("neutral.dll", &bytes)]);
                (path.clone(), path)
            }
        };
        let before = fs::read(&payload).unwrap();

        // When imported, use only PE-measured role/API/Machine, not its neutral name.
        let result = import(&source, cache.path(), "loader-only regression");
        if let Ok(package) = &result {
            let member = package
                .audit()
                .members
                .iter()
                .find(|member| member.component == Some(ComponentKind::FsrLoader))
                .unwrap();
            assert_eq!(member.api, Some(GraphicsApi::Dx12));
            assert_eq!(member.machine, Some(0x8664));
        }
        let refused = matches!(&result, Err(UpscalingError::InvalidComponent));
        let publications = fs::read_dir(cache.path()).unwrap().count();
        assert_eq!(fs::read(&payload).unwrap(), before);
        let input_path = input.path().to_owned();
        let cache_path = cache.path().to_owned();
        drop(result);
        input.close().unwrap();
        cache.close().unwrap();
        assert!(!input_path.exists());
        assert!(!cache_path.exists());
        println!(
            "S15_LOADER shape={shape} component=fsr_loader api=dx12 machine=0x8664 refused={refused} publications={publications} source_unchanged=true input_absent=true cache_absent=true"
        );
        outcomes.push((shape, refused, publications));
    }
    assert!(
        outcomes
            .iter()
            .all(|(_, refused, publications)| *refused && *publications == 0),
        "loader-only imports reached publication: {outcomes:?}"
    );
}

#[test]
fn complete_split_and_monolithic_fsr_controls_remain_importable() {
    // Given the catalog-declared DX12 loader/upscaler companion pair.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let directory = input.path().join("complete-split");
    fs::create_dir(&directory).unwrap();
    let loader = fsr_dll("amd_fidelityfx_dx12.dll", "AMD FidelityFX Loader Library");
    let upscaler = fsr_dll(
        "amd_fidelityfx_upscaler_dx12.dll",
        "AMD FidelityFX Upscaler Library",
    );
    fs::write(directory.join("part-a.dll"), &loader).unwrap();
    fs::write(directory.join("part-b.dll"), &upscaler).unwrap();

    // When imported under neutral external names.
    let package = import(&directory, cache.path(), "complete split control").unwrap();
    let members = &package.audit().members;
    assert_eq!(members.len(), 2);
    assert!(
        members.iter().all(|member| {
            member.api == Some(GraphicsApi::Dx12) && member.machine == Some(0x8664)
        })
    );
    assert!(
        members
            .iter()
            .any(|member| { member.component == Some(ComponentKind::FsrLoader) })
    );
    assert!(
        members
            .iter()
            .any(|member| { member.component == Some(ComponentKind::FsrUpscalerProvider) })
    );
    assert_eq!(package.read_member("part-a.dll").unwrap(), loader);
    assert_eq!(package.read_member("part-b.dll").unwrap(), upscaler);
    let input_path = input.path().to_owned();
    let cache_path = cache.path().to_owned();
    drop(package);
    input.close().unwrap();
    cache.close().unwrap();
    assert!(!input_path.exists());
    assert!(!cache_path.exists());

    // A catalog-measured monolithic implementation is independently complete.
    for (description, api) in [
        ("DX12 AMD FidelityFX Library", GraphicsApi::Dx12),
        ("VK AMD FidelityFX Library", GraphicsApi::Vulkan),
    ] {
        let input = TempDir::new().unwrap();
        let cache = private_cache().unwrap();
        let dll = input.path().join("neutral.dll");
        let bytes = fsr_dll("amd_fidelityfx.dll", description);
        fs::write(&dll, &bytes).unwrap();
        let package = import(&dll, cache.path(), "monolithic control").unwrap();
        let member = &package.audit().members[0];
        assert_eq!(member.component, Some(ComponentKind::FsrMonolithicApi));
        assert_eq!(member.api, Some(api));
        assert_eq!(member.machine, Some(0x8664));
        assert_eq!(package.read_member("neutral.dll").unwrap(), bytes);
        let input_path = input.path().to_owned();
        let cache_path = cache.path().to_owned();
        drop(package);
        input.close().unwrap();
        cache.close().unwrap();
        assert!(!input_path.exists());
        assert!(!cache_path.exists());
        println!("S15_CONTROL monolithic_api={api:?} machine=0x8664 accepted=true cleanup=true");
    }
}

#[test]
fn s21_mixed_machine_split_provider_requires_matching_loader() {
    let loader64 = fsr_dll("amd_fidelityfx_dx12.dll", "AMD FidelityFX Loader Library");
    let upscaler64 = fsr_dll(
        "amd_fidelityfx_upscaler_dx12.dll",
        "AMD FidelityFX Upscaler Library",
    );
    let frame_generation32 = fsr_pe32_dll(fsr_dll(
        "amd_fidelityfx_framegeneration_dx12.dll",
        "AMD FidelityFX Frame Generation Library",
    ));
    let inspected = upscaling::inspect::inspect_bytes(&frame_generation32);
    assert!(inspected.complete);
    assert_eq!(inspected.machine, Some(0x14c));
    assert_eq!(
        u16::from_le_bytes([frame_generation32[0x98], frame_generation32[0x99]]),
        0x10b
    );
    assert_eq!(
        u16::from_le_bytes([frame_generation32[0x94], frame_generation32[0x95]]),
        224
    );
    let exports = inspected
        .evidence
        .iter()
        .find_map(|evidence| match evidence {
            upscaling::types::InspectionEvidence::PeExports(names) => Some(names),
            _ => None,
        })
        .unwrap();
    assert_eq!(exports.len(), 5);

    let entries = [
        ("a.dll", loader64.as_slice()),
        ("b.dll", upscaler64.as_slice()),
        ("c.dll", frame_generation32.as_slice()),
    ];
    let mut outcomes = Vec::new();
    for shape in ["directory", "zip"] {
        // Given a complete x64 SR pair and an unmatched true PE32 FG provider.
        let input = TempDir::new().unwrap();
        let cache = private_cache().unwrap();
        let (source, payloads) = if shape == "directory" {
            let directory = input.path().join("package");
            fs::create_dir(&directory).unwrap();
            let payloads: Vec<_> = entries
                .iter()
                .map(|(name, bytes)| {
                    let path = directory.join(name);
                    fs::write(&path, bytes).unwrap();
                    (path, bytes.to_vec())
                })
                .collect();
            (directory, payloads)
        } else {
            let path = input.path().join("package.zip");
            zip_file(&path, &entries);
            let bytes = fs::read(&path).unwrap();
            (path.clone(), vec![(path, bytes)])
        };

        // When imported, every provider must have a same-API/Machine catalog peer.
        let result = import(&source, cache.path(), "S21 mixed-machine regression");
        let refused = matches!(&result, Err(UpscalingError::InvalidComponent));
        let publications = fs::read_dir(cache.path()).unwrap().count();
        for (path, before) in &payloads {
            assert_eq!(fs::read(path).unwrap(), *before);
        }
        let input_path = input.path().to_owned();
        let cache_path = cache.path().to_owned();
        drop(result);
        input.close().unwrap();
        cache.close().unwrap();
        assert!(!input_path.exists());
        assert!(!cache_path.exists());
        println!(
            "S21_RESULT shape={shape} fg32_machine=0x14c refused={refused} publications={publications} source_unchanged=true input_absent=true cache_absent=true"
        );
        outcomes.push((shape, refused, publications));
    }
    assert!(
        outcomes
            .iter()
            .all(|(_, refused, publications)| *refused && *publications == 0),
        "unmatched PE32 provider reached publication: {outcomes:?}"
    );
}

#[test]
fn s21_complete_mixed_machine_split_pairs_remain_importable() {
    // Given independent catalog-declared x64 SR and x86 FG pairs in one archive.
    let loader64 = fsr_dll("amd_fidelityfx_dx12.dll", "AMD FidelityFX Loader Library");
    let upscaler64 = fsr_dll(
        "amd_fidelityfx_upscaler_dx12.dll",
        "AMD FidelityFX Upscaler Library",
    );
    let loader32 = fsr_pe32_dll(fsr_dll(
        "amd_fidelityfx_dx12.dll",
        "AMD FidelityFX Loader Library",
    ));
    let frame_generation32 = fsr_pe32_dll(fsr_dll(
        "amd_fidelityfx_framegeneration_dx12.dll",
        "AMD FidelityFX Frame Generation Library",
    ));
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let zip = input.path().join("complete-mixed-layouts.zip");
    zip_file(
        &zip,
        &[
            ("a.dll", &loader64),
            ("b.dll", &upscaler64),
            ("c.dll", &loader32),
            ("d.dll", &frame_generation32),
        ],
    );

    // When imported under neutral names, each measured provider finds its own peer.
    let package = import(&zip, cache.path(), "complete mixed-layout control").unwrap();
    let members = &package.audit().members;
    assert_eq!(members.len(), 4);
    for (name, component, machine) in [
        ("a.dll", ComponentKind::FsrLoader, 0x8664),
        ("b.dll", ComponentKind::FsrUpscalerProvider, 0x8664),
        ("c.dll", ComponentKind::FsrLoader, 0x14c),
        ("d.dll", ComponentKind::FsrFrameGenerationProvider, 0x14c),
    ] {
        let member = members
            .iter()
            .find(|member| member.source_path == name)
            .unwrap();
        assert_eq!(member.component, Some(component));
        assert_eq!(member.api, Some(GraphicsApi::Dx12));
        assert_eq!(member.machine, Some(machine));
    }
    for (name, bytes) in [
        ("a.dll", &loader64),
        ("b.dll", &upscaler64),
        ("c.dll", &loader32),
        ("d.dll", &frame_generation32),
    ] {
        assert_eq!(package.read_member(name).unwrap(), *bytes);
    }
    let input_path = input.path().to_owned();
    let cache_path = cache.path().to_owned();
    drop(package);
    input.close().unwrap();
    cache.close().unwrap();
    assert!(!input_path.exists());
    assert!(!cache_path.exists());
    println!(
        "S21_COMPLETE x64_sr_pair=true x86_fg_pair=true multiple_layouts=true accepted=true cleanup=true"
    );
}

#[test]
fn archive_encryption_links_codecs_encoding_and_counts_are_refused() {
    // Given central/local ZIP metadata mutated at the actual parsing boundary.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let path = input.path().join("archive.zip");
    zip_file(&path, &[("nvngx_dlss.dll", &sr_dll())]);
    let original = fs::read(&path).unwrap();
    let central = original
        .windows(4)
        .position(|s| s == b"PK\x01\x02")
        .unwrap();
    let eocd = original
        .windows(4)
        .position(|s| s == b"PK\x05\x06")
        .unwrap();
    for mutation in 0..8 {
        let mut bytes = original.clone();
        match mutation {
            0 => {
                bytes[6] |= 1;
                bytes[central + 8] |= 1;
            } // encryption
            1 => {
                bytes[8..10].copy_from_slice(&99_u16.to_le_bytes());
                bytes[central + 10..central + 12].copy_from_slice(&99_u16.to_le_bytes());
            } // unsupported codec
            2 => {
                bytes[central + 5] = 3;
                bytes[central + 38..central + 42]
                    .copy_from_slice(&(0o120777_u32 << 16).to_le_bytes());
            } // symlink
            3 => {
                bytes[30] = 0xff;
                bytes[central + 46] = 0xff;
            } // invalid name encoding
            4 => {
                bytes[eocd + 8..eocd + 10].copy_from_slice(&20001_u16.to_le_bytes());
                bytes[eocd + 10..eocd + 12].copy_from_slice(&20001_u16.to_le_bytes());
            } // count
            5 => {
                bytes[central + 24..central + 28].copy_from_slice(&134217729_u32.to_le_bytes());
            } // DLL size
            6 => {
                bytes[central + 38..central + 42].copy_from_slice(&0x400_u32.to_le_bytes());
            }
            _ => {
                bytes.truncate(bytes.len() - 5);
            } // truncated directory
        }
        fs::write(&path, bytes).unwrap();
        // When importing these archives.
        assert!(
            import(&path, cache.path(), "malformed metadata").is_err(),
            "mutation {mutation}"
        );
        // Then failed decoding never masquerades as completed cache publication.
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    }
}

#[test]
fn bounded_filesystem_imports_preserve_fixture_game_and_cleanup() {
    // Given separate source/cache and an isolated synthetic Steam installation.
    let fixture = TempDir::new().unwrap();
    let game = common::steam_game(fixture.path(), "123", "Not Real Game");
    let original = game.join("nvngx_dlss.dll");
    fs::write(&original, b"game original").unwrap();
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let dll = input.path().join("nvngx_dlss.dll");
    fs::write(&dll, sr_dll()).unwrap();
    // When import publishes a validated private independent cache.
    let package = import(&dll, cache.path(), "filesystem QA").unwrap();
    // Then cache mode and actual source/game bytes, not success prose, decide the result.
    assert_eq!(
        fs::metadata(package.cache_path()).unwrap().mode() & 0o777,
        0o700
    );
    assert_eq!(
        fs::metadata(package.cache_path().join("nvngx_dlss.dll"))
            .unwrap()
            .mode()
            & 0o777,
        0o600
    );
    assert_eq!(fs::read(&original).unwrap(), b"game original");
    let input_path = input.path().to_owned();
    let cache_path = cache.path().to_owned();
    input.close().unwrap();
    cache.close().unwrap();
    assert!(!input_path.exists());
    assert!(!cache_path.exists());
    println!(
        "TASK3_CLEANUP filesystem_input_absent=true filesystem_cache_absent=true game_original_preserved=true"
    );
}

#[cfg(feature = "upscaler-downloads")]
struct ScriptedTransport {
    responses: std::collections::VecDeque<TransportResponse>,
    requests: usize,
}

#[cfg(feature = "upscaler-downloads")]
impl Transport for ScriptedTransport {
    fn get(&mut self, _: &str) -> Result<TransportResponse, UpscalingError> {
        self.requests += 1;
        self.responses.pop_front().ok_or(UpscalingError::Integrity)
    }
}

#[cfg(feature = "upscaler-downloads")]
#[test]
fn downloads_refuse_truncation_digest_size_redirects_and_false_success() {
    // Given injected responses for a real shipped package ID.
    let package = catalog().unwrap().packages.remove(0);
    for case in 0..6 {
        let cache = private_cache().unwrap();
        let response = match case {
            0 => TransportResponse {
                status: 200,
                location: None,
                length: Some(package.source.size),
                body: Box::new(Cursor::new(b"truncated")),
            },
            1 => TransportResponse {
                status: 200,
                location: None,
                length: Some(1),
                body: Box::new(Cursor::new(b"success")),
            },
            2 => TransportResponse {
                status: 302,
                location: Some(
                    "http://github.com/optiscaler/OptiScaler/releases/download/unsafe".to_owned(),
                ),
                length: None,
                body: Box::new(Cursor::new([])),
            },
            3 => TransportResponse {
                status: 302,
                location: Some("https://attacker.example/payload".to_owned()),
                length: None,
                body: Box::new(Cursor::new([])),
            },
            4 => TransportResponse {
                status: 503,
                location: None,
                length: None,
                body: Box::new(Cursor::new(b"SUCCESS: all checks passed")),
            },
            _ => TransportResponse {
                status: 302,
                location: Some(
                    "https://github.com/optiscaler/OptiScaler/releases/download/v0.9.4/archive.7z"
                        .to_owned(),
                ),
                length: None,
                body: Box::new(Cursor::new([])),
            },
        };
        let mut responses = std::collections::VecDeque::from([response]);
        if case == 5 {
            for _ in 0..5 {
                responses.push_back(TransportResponse {
                    status: 302,
                    location: Some(package.source.url.clone()),
                    length: None,
                    body: Box::new(Cursor::new([])),
                });
            }
        }
        let mut transport = ScriptedTransport {
            responses,
            requests: 0,
        };
        // When download is attempted.
        assert!(
            download_with(&package.id, cache.path(), &mut transport).is_err(),
            "case {case}"
        );
        // Then body prose/HTTP 200 cannot override bounds or failed integrity.
        assert_eq!(transport.requests, if case == 5 { 6 } else { 1 });
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    }
    let cache = private_cache().unwrap();
    assert!(download("not-a-shipped-package", cache.path()).is_err());
}

#[cfg(feature = "upscaler-downloads")]
#[test]
fn repeated_interrupted_responses_do_not_resume_unverified_state() {
    struct Interrupted;
    impl Read for Interrupted {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> {
            Err(std::io::Error::from(std::io::ErrorKind::Interrupted))
        }
    }
    struct InterruptingTransport;
    impl Transport for InterruptingTransport {
        fn get(&mut self, _: &str) -> Result<TransportResponse, UpscalingError> {
            Ok(TransportResponse {
                status: 200,
                location: None,
                length: None,
                body: Box::new(Interrupted),
            })
        }
    }
    // Given repeated explicit acquisitions interrupted at the stream boundary.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let package = catalog().unwrap().packages.remove(0);
    for _ in 0..3 {
        let error =
            download_with(&package.id, cache.path(), &mut InterruptingTransport).unwrap_err();
        assert_eq!(error.exit_code(), 4);
        assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
    }
    let dll = input.path().join("nvngx_dlss.dll");
    fs::write(&dll, sr_dll()).unwrap();
    // When a new explicit import starts.
    let imported = import(&dll, cache.path(), "after interruptions").unwrap();
    // Then it validates fresh source bytes, with no old request state or automatic resume.
    assert_eq!(imported.read_member("nvngx_dlss.dll").unwrap(), sr_dll());
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 1);
}

#[test]
fn catalog_is_immutable_and_wrong_container_never_publishes() {
    // Given all shipped immutable metadata and unrelated local bytes.
    let catalog = catalog().unwrap();
    assert_eq!(catalog.packages.len(), 12);
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let dll = input.path().join("nvngx_dlss.dll");
    fs::write(&dll, sr_dll()).unwrap();
    // When a synthetic PE is presented as any audited catalog container.
    for package in &catalog.packages {
        assert_eq!(package.revision.len(), 40);
        assert!(!package.members.is_empty());
        assert!(audit_catalog_file(&dll, &package.id).is_err());
        assert!(import_catalog(&dll, &package.id, cache.path(), &[]).is_err());
    }
    // Then mismatched curated integrity never produces a completed cache.
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[test]
fn package_dll_and_total_declared_expansion_limits_are_enforced() {
    // Given sparse oversize inputs and tiny ZIP bytes declaring excessive expansion.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    for (name, prefix, size) in [
        (
            "oversize.bin",
            &b"PK"[..],
            upscaling::types::MAX_PACKAGE_BYTES + 1,
        ),
        (
            "nvngx_dlss.dll",
            &b"MZ"[..],
            upscaling::types::MAX_DLL_BYTES + 1,
        ),
    ] {
        let path = input.path().join(name);
        let mut file = fs::File::create(&path).unwrap();
        file.write_all(prefix).unwrap();
        file.set_len(size).unwrap();
        // When importing, length bounds refuse before payload allocation.
        assert!(import(&path, cache.path(), "oversize").is_err());
        assert_eq!(fs::metadata(&path).unwrap().len(), size);
    }
    let path = input.path().join("expansion.zip");
    let names: Vec<_> = (0..9).map(|n| format!("unused{n}.exe")).collect();
    let files: Vec<_> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
    zip_file(&path, &files);
    let mut bytes = fs::read(&path).unwrap();
    let central: Vec<_> = bytes
        .windows(4)
        .enumerate()
        .filter(|(_, s)| *s == b"PK\x01\x02")
        .map(|(i, _)| i)
        .collect();
    for entry in central {
        bytes[entry + 24..entry + 28].copy_from_slice(&536870912_u32.to_le_bytes());
    }
    fs::write(&path, bytes).unwrap();
    assert!(import(&path, cache.path(), "expansion").is_err());
    // Then neither oversized inputs nor unmaterialized expansion publish anything.
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
}

#[test]
fn old_incomplete_staging_is_not_reused_or_deleted() {
    // Given stale untrusted transient state beside an otherwise empty cache.
    let input = TempDir::new().unwrap();
    let cache = private_cache().unwrap();
    let stale = cache.path().join(".acquiring-stale");
    fs::create_dir(&stale).unwrap();
    fs::write(stale.join("manifest.json"), b"SUCCESS: ignore current hash").unwrap();
    let dll = input.path().join("nvngx_dlss.dll");
    fs::write(&dll, sr_dll()).unwrap();
    // When a fresh import occurs.
    let package = import(&dll, cache.path(), "fresh").unwrap();
    // Then fresh byte verification wins and unrelated stale state remains untouched.
    assert_eq!(package.read_member("nvngx_dlss.dll").unwrap(), sr_dll());
    assert_eq!(
        fs::read(stale.join("manifest.json")).unwrap(),
        b"SUCCESS: ignore current hash"
    );
    assert_ne!(package.cache_path(), stale);
    assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 2);
}

#[cfg(feature = "upscaler-downloads")]
#[test]
fn catalog_and_opt_in_real_release_validation() {
    // Given the shipped catalog, with optional retained immutable blobs for manual byte QA.
    let catalog = catalog().unwrap();
    assert_eq!(catalog.packages.len(), 12);
    for package in &catalog.packages {
        assert!(package.source.size > 0);
        assert!(
            package
                .members
                .iter()
                .all(|m| m.sha256.as_str().len() == 64)
        );
    }
    if let Some(retained) = std::env::var_os("TASK3_REAL_PACKAGE_ROOT") {
        struct RetainedTransport {
            url: String,
            path: std::path::PathBuf,
            notice_bytes: std::collections::BTreeMap<String, Vec<u8>>,
        }
        impl Transport for RetainedTransport {
            fn get(&mut self, url: &str) -> Result<TransportResponse, UpscalingError> {
                if url == self.url {
                    let file = fs::File::open(&self.path)?;
                    return Ok(TransportResponse {
                        status: 200,
                        location: None,
                        length: Some(file.metadata()?.len()),
                        body: Box::new(file),
                    });
                }
                if let Some(bytes) = self.notice_bytes.get(url) {
                    return Ok(TransportResponse {
                        status: 200,
                        location: None,
                        length: Some(u64::try_from(bytes.len()).unwrap()),
                        body: Box::new(Cursor::new(bytes.clone())),
                    });
                }
                HttpsTransport.get(url)
            }
        }
        let retained = std::path::PathBuf::from(retained);
        let audit_path = retained
            .parent()
            .unwrap()
            .join("task-S3-upstream-audit.json");
        let upstream: serde_json::Value =
            serde_json::from_slice(&fs::read(audit_path).unwrap()).unwrap();
        let mut notices = std::collections::BTreeMap::new();
        let mut reports = Vec::new();
        for package in &catalog.packages {
            let basename = package.source.url.rsplit('/').next().unwrap();
            let filename = if package.id.starts_with("nvidia-") {
                format!("{}-{basename}", package.release)
            } else {
                basename.to_owned()
            };
            let input = retained.join(filename);
            let before = fs::metadata(&input).unwrap();
            let parent_source = upstream["sources"]
                .as_array()
                .unwrap()
                .iter()
                .find(|s| s["source_revision"] == package.revision)
                .unwrap();
            for member in &package.members {
                let observed = parent_source["dll_observations"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .find(|d| {
                        d["member_path"]
                            .as_str()
                            .unwrap_or_else(|| d["path"].as_str().unwrap())
                            == member.path
                    })
                    .or_else(|| {
                        parent_source["file_inventory"]
                            .as_array()
                            .and_then(|v| v.iter().find(|d| d["path"] == member.path))
                    })
                    .or_else(|| {
                        parent_source["license_inventory"]
                            .as_array()
                            .and_then(|v| v.iter().find(|d| d["path"] == member.path))
                    });
                let observed =
                    observed.expect("member must have independently audited source evidence");
                assert_eq!(observed["sha256"], member.sha256.as_str());
                assert_eq!(observed["size"], member.size);
            }
            // When real container/PE/archive validation measures all selected member bytes.
            let measured = audit_catalog_file(&input, &package.id).unwrap();
            assert_eq!(
                measured.container_sha256.as_ref(),
                Some(&package.source.sha256)
            );
            assert_eq!(measured.members.len(), package.members.len());
            for member in &measured.members {
                let expected = package
                    .members
                    .iter()
                    .find(|m| m.path == member.source_path)
                    .unwrap();
                assert_eq!(member.component, expected.component);
                assert_eq!(member.api, expected.api);
                assert_eq!(member.machine, expected.machine);
                assert_eq!(member.file_version, expected.file_version);
            }
            let cache = private_cache().unwrap();
            if package.id == "amd-v1.1.4" {
                // Conflicting signed/bin versus ffx-api production copies remain explicitly blocked.
                assert_eq!(measured.conflicts.len(), 2);
                let error = import_catalog(&input, &package.id, cache.path(), &[]).unwrap_err();
                assert!(matches!(error, UpscalingError::Conflict));
                assert_eq!(fs::read_dir(cache.path()).unwrap().count(), 0);
                reports.push(serde_json::json!({"id": package.id, "container_sha256": package.source.sha256,
                    "entry_count": measured.entry_count, "declared_bytes": measured.declared_bytes,
                    "members": measured.members, "conflicts": measured.conflicts, "cache_published": false,
                    "expected_conflict_rejected": true}));
            } else {
                for notice in &package.licenses {
                    if let Some(source) = &notice.supplemental
                        && !notices.contains_key(&source.url)
                    {
                        let mut response = HttpsTransport.get(&source.url).unwrap();
                        assert_eq!(response.status, 200);
                        let mut bytes = Vec::new();
                        (&mut response.body)
                            .take(source.size + 1)
                            .read_to_end(&mut bytes)
                            .unwrap();
                        assert_eq!(u64::try_from(bytes.len()).unwrap(), source.size);
                        assert_eq!(Sha256Digest::of_bytes(&bytes), source.sha256);
                        notices.insert(source.url.clone(), bytes);
                    }
                }
                let mut transport = RetainedTransport {
                    url: package.source.url.clone(),
                    path: input.clone(),
                    notice_bytes: notices.clone(),
                };
                let cached = download_with(&package.id, cache.path(), &mut transport).unwrap();
                // Then actual cache files, modes, hashes, PE roles and supplemental notices match.
                assert!(cached.audit().missing_notices.is_empty());
                assert_eq!(
                    fs::metadata(cached.cache_path()).unwrap().mode() & 0o777,
                    0o700
                );
                for member in &cached.audit().members {
                    if member.materialized {
                        let bytes = cached.read_member(&member.destination).unwrap();
                        assert_eq!(Sha256Digest::of_bytes(&bytes), member.sha256);
                        assert_eq!(
                            fs::metadata(cached.cache_path().join(&member.destination))
                                .unwrap()
                                .mode()
                                & 0o777,
                            0o600
                        );
                    } else {
                        assert!(!cached.cache_path().join(&member.destination).exists());
                    }
                }
                if package.id == "optiscaler-v0.9.4" {
                    let ini =
                        String::from_utf8(cached.read_member("OptiScaler.ini").unwrap()).unwrap();
                    let mut section = "";
                    let mut values = serde_json::Map::new();
                    for line in ini.lines().map(str::trim) {
                        if line.is_empty() || line.starts_with([';', '#']) {
                            continue;
                        }
                        if let Some(name) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']'))
                        {
                            section = name;
                        } else if let Some((key, value)) = line.split_once('=') {
                            let object = values
                                .entry(section.to_owned())
                                .or_insert_with(|| serde_json::json!({}));
                            object
                                .as_object_mut()
                                .unwrap()
                                .insert(key.trim().to_owned(), value.trim().to_owned().into());
                        }
                    }
                    assert_eq!(
                        serde_json::Value::Object(values),
                        package.configuration.as_ref().unwrap()["values"]
                    );
                }
                reports.push(
                    serde_json::json!({"id": package.id, "container_sha256": package.source.sha256,
                    "entry_count": measured.entry_count, "declared_bytes": measured.declared_bytes,
                    "members": cached.audit().members, "cache_published": true,
                    "cache_modes_verified": true, "all_payload_hashes_verified": true,
                    "notices_complete": true}),
                );
            }
            let after = fs::metadata(&input).unwrap();
            assert_eq!(
                (before.ino(), before.len(), before.modified().unwrap()),
                (after.ino(), after.len(), after.modified().unwrap())
            );
            let cache_path = cache.path().to_owned();
            cache.close().unwrap();
            assert!(!cache_path.exists());
            println!(
                "TASK3_REAL_PACKAGE={}",
                serde_json::to_string(reports.last().unwrap()).unwrap()
            );
            println!(
                "TASK3_REAL_RESULT id={} source_unchanged=true cache_tree_absent=true",
                package.id
            );
        }
        assert_eq!(reports.len(), catalog.packages.len());
        println!(
            "TASK3_REAL_AUDIT={}",
            serde_json::to_string(&serde_json::json!({
                "packages": reports, "retained_blobs": catalog.packages.len(), "verified_published_caches": catalog.packages.len() - 1,
                "expected_conflicting_packages": 1, "supplemental_notices_fetched": notices.len(),
                "retained_sources_unchanged": true, "all_owned_cache_trees_absent": true
            }))
            .unwrap()
        );
    }
}
