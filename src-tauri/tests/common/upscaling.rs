#[path = "dlss.rs"]
mod dlss;
pub use dlss::{steam_game, versioned_dll};

/// Extend the legacy fixture with real export and version-string directories.
pub fn versioned_export_dll(is_64_bit: bool, exports: &[&str], original: &str) -> Vec<u8> {
    assert!(exports.len() <= 16);
    let mut bytes = versioned_dll(is_64_bit);
    bytes.resize(3072, 0);
    bytes[0x86..0x88].copy_from_slice(&2_u16.to_le_bytes());
    let optional = 0x98;
    let optional_size = if is_64_bit { 240 } else { 224 };
    let directories = optional + if is_64_bit { 112 } else { 96 };
    bytes[optional + 56..optional + 60].copy_from_slice(&0x3000_u32.to_le_bytes());
    bytes[directories..directories + 4].copy_from_slice(&0x2000_u32.to_le_bytes());
    bytes[directories + 4..directories + 8].copy_from_slice(&0x300_u32.to_le_bytes());
    let section = optional + optional_size + 40;
    bytes[section..section + 8].copy_from_slice(b".edata\0\0");
    for (offset, value) in [(8, 0x800_u32), (12, 0x2000), (16, 0x800), (20, 0x400)] {
        bytes[section + offset..section + offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    let count = u32::try_from(exports.len()).unwrap();
    for (offset, value) in [
        (12, 0x2100_u32),
        (16, 1),
        (20, count),
        (24, count),
        (28, 0x2080),
        (32, 0x2040),
        (36, 0x20c0),
    ] {
        bytes[0x400 + offset..0x404 + offset].copy_from_slice(&value.to_le_bytes());
    }
    let mut cursor = 0x500;
    bytes[cursor..cursor + 12].copy_from_slice(b"fixture.dll\0");
    cursor += 12;
    for (index, name) in exports.iter().enumerate() {
        let rva = 0x2000_u32 + u32::try_from(cursor - 0x400).unwrap();
        bytes[0x440 + index * 4..0x444 + index * 4].copy_from_slice(&rva.to_le_bytes());
        bytes[0x480 + index * 4..0x484 + index * 4].copy_from_slice(&0x2300_u32.to_le_bytes());
        bytes[0x4c0 + index * 2..0x4c2 + index * 2]
            .copy_from_slice(&u16::try_from(index).unwrap().to_le_bytes());
        bytes[cursor..cursor + name.len()].copy_from_slice(name.as_bytes());
        cursor += name.len() + 1;
    }
    assert!(cursor < 0x700);
    let value: Vec<u8> = original
        .encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect();
    let string = version_block(
        "OriginalFilename",
        1,
        &value,
        u16::try_from(value.len() / 2).unwrap(),
        &[],
    );
    let table = version_block("040904B0", 1, &[], 0, &[string]);
    let strings = version_block("StringFileInfo", 1, &[], 0, &[table]);
    let translation = [0x09, 0x04, 0xb0, 0x04];
    let variable = version_block("Translation", 0, &translation, 4, &[]);
    let variables = version_block("VarFileInfo", 1, &[], 0, &[variable]);
    let fixed = bytes[0x288..0x2bc].to_vec();
    let resource = version_block("VS_VERSION_INFO", 0, &fixed, 52, &[strings, variables]);
    assert!(resource.len() <= 0x1a0);
    bytes[0x260..0x260 + resource.len()].copy_from_slice(&resource);
    bytes[0x24c..0x250].copy_from_slice(&u32::try_from(resource.len()).unwrap().to_le_bytes());
    bytes
}

fn version_block(
    key: &str,
    kind: u16,
    value: &[u8],
    value_length: u16,
    children: &[Vec<u8>],
) -> Vec<u8> {
    let mut block = vec![0; 6];
    block[2..4].copy_from_slice(&value_length.to_le_bytes());
    block[4..6].copy_from_slice(&kind.to_le_bytes());
    block.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    block.resize(block.len().next_multiple_of(4), 0);
    block.extend_from_slice(value);
    for child in children {
        block.resize(block.len().next_multiple_of(4), 0);
        block.extend_from_slice(child);
    }
    let length = u16::try_from(block.len()).unwrap();
    block[..2].copy_from_slice(&length.to_le_bytes());
    block
}
