use std::fs;
use std::path::Path;

/// Minimal PE with a real RT_VERSION resource. ProductVersion deliberately differs.
pub fn versioned_dll(is_64_bit: bool) -> Vec<u8> {
    let mut bytes = vec![0; 1024];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    let optional_size: u16 = if is_64_bit { 240 } else { 224 };
    let machine: u16 = if is_64_bit { 0x8664 } else { 0x14c };
    bytes[0x84..0x86].copy_from_slice(&machine.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&1_u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&optional_size.to_le_bytes());
    let optional = 0x98;
    let magic: u16 = if is_64_bit { 0x20b } else { 0x10b };
    bytes[optional..optional + 2].copy_from_slice(&magic.to_le_bytes());
    let directories = optional + if is_64_bit { 112 } else { 96 };
    for (offset, value) in [
        (optional + 32, 0x1000_u32),
        (optional + 36, 0x200),
        (optional + 56, 0x2000),
        (optional + 60, 0x200),
        (directories - 4, 16),
        (directories + 16, 0x1000),
        (directories + 20, 0x200),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let section = optional + usize::from(optional_size);
    bytes[section..section + 8].copy_from_slice(b".rsrc\0\0\0");
    for (offset, value) in [(8, 0x200_u32), (12, 0x1000), (16, 0x200), (20, 0x200)] {
        bytes[section + offset..section + offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (directory, name, target) in [
        (0x200, 16_u32, 0x80000018_u32),
        (0x218, 1, 0x80000030),
        (0x230, 0x409, 0x48),
    ] {
        bytes[directory + 14..directory + 16].copy_from_slice(&1_u16.to_le_bytes());
        bytes[directory + 16..directory + 20].copy_from_slice(&name.to_le_bytes());
        bytes[directory + 20..directory + 24].copy_from_slice(&target.to_le_bytes());
    }
    bytes[0x248..0x24c].copy_from_slice(&0x1060_u32.to_le_bytes());
    bytes[0x24c..0x250].copy_from_slice(&92_u32.to_le_bytes());
    bytes[0x260..0x262].copy_from_slice(&92_u16.to_le_bytes());
    bytes[0x262..0x264].copy_from_slice(&52_u16.to_le_bytes());
    for (i, word) in "VS_VERSION_INFO\0".encode_utf16().enumerate() {
        bytes[0x266 + i * 2..0x268 + i * 2].copy_from_slice(&word.to_le_bytes());
    }
    for (i, word) in [
        0xfeef04bd_u32,
        0x10000,
        0x30007,
        0x140000,
        0x40000,
        0,
        0x3f,
        0,
        0x40004,
        2,
        0,
        0,
        0,
    ]
    .into_iter()
    .enumerate()
    {
        bytes[0x288 + i * 4..0x28c + i * 4].copy_from_slice(&word.to_le_bytes());
    }
    bytes
}

pub fn steam_game(root: &Path, id: &str, install_dir: &str) -> std::path::PathBuf {
    let steamapps = root.join("steamapps");
    let install = steamapps.join("common").join(install_dir);
    fs::create_dir_all(&install).unwrap();
    fs::write(
        steamapps.join(format!("appmanifest_{id}.acf")),
        format!(
            "\"AppState\"\n{{\n\"appid\" \"{id}\"\n\"name\" \"DLSS Test\"\n\"installdir\" \"{install_dir}\"\n}}"
        ),
    )
    .unwrap();
    install
}
