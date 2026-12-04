//! Synthetic, never executed PE DLLs with real resources and export tables.

fn block(key: &str, value: &[u8], text: bool, children: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = vec![0; 6];
    bytes.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes.extend(value);
    for child in children {
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes.extend(child);
    }
    let length = u16::try_from(bytes.len()).unwrap();
    let values = u16::try_from(if text { value.len() / 2 } else { value.len() }).unwrap();
    bytes[..2].copy_from_slice(&length.to_le_bytes());
    bytes[2..4].copy_from_slice(&values.to_le_bytes());
    bytes[4..6].copy_from_slice(&u16::from(text).to_le_bytes());
    bytes
}

pub fn image(metadata: [&str; 3], exports: &[&str], version: u16) -> Vec<u8> {
    let mut bytes = vec![0; 4096];
    bytes[..2].copy_from_slice(b"MZ");
    bytes[0x3c..0x40].copy_from_slice(&0x80_u32.to_le_bytes());
    bytes[0x80..0x84].copy_from_slice(b"PE\0\0");
    bytes[0x84..0x86].copy_from_slice(&0x8664_u16.to_le_bytes());
    bytes[0x86..0x88].copy_from_slice(&2_u16.to_le_bytes());
    bytes[0x94..0x96].copy_from_slice(&240_u16.to_le_bytes());
    bytes[0x96..0x98].copy_from_slice(&0x2022_u16.to_le_bytes());
    bytes[0x98..0x9a].copy_from_slice(&0x20b_u16.to_le_bytes());
    for (offset, value) in [
        (0xb8, 0x1000_u32),
        (0xbc, 0x200),
        (0xd0, 0x3000),
        (0xd4, 0x200),
        (0x104, 16),
        (0x108, 0x2000),
        (0x10c, 0x400),
        (0x118, 0x1000),
        (0x11c, 0x600),
    ] {
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (section, name, virtual_address, raw, size) in [
        (0x188, b".rsrc\0\0\0", 0x1000_u32, 0x200_u32, 0x600_u32),
        (0x1b0, b".edata\0\0", 0x2000, 0x800, 0x400),
    ] {
        bytes[section..section + 8].copy_from_slice(name);
        for (offset, value) in [(8, size), (12, virtual_address), (16, size), (20, raw)] {
            bytes[section + offset..section + offset + 4].copy_from_slice(&value.to_le_bytes());
        }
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
    let strings = ["OriginalFilename", "ProductName", "FileDescription"]
        .into_iter()
        .zip(metadata)
        .map(|(key, value)| {
            let value = value
                .encode_utf16()
                .chain([0])
                .flat_map(u16::to_le_bytes)
                .collect::<Vec<_>>();
            block(key, &value, true, &[])
        })
        .collect::<Vec<_>>();
    let table = block("040904B0", &[], true, &strings);
    let string_info = block("StringFileInfo", &[], true, &[table]);
    let translation = block("Translation", &[9, 4, 0xb0, 4], false, &[]);
    let var_info = block("VarFileInfo", &[], true, &[translation]);
    let fixed = [
        0xfeef04bd_u32,
        0x10000,
        u32::from(version) << 16,
        0,
        0,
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
    .flat_map(u32::to_le_bytes)
    .collect::<Vec<_>>();
    let root = block("VS_VERSION_INFO", &fixed, false, &[string_info, var_info]);
    assert!(root.len() < 0x5a0);
    bytes[0x260..0x260 + root.len()].copy_from_slice(&root);
    bytes[0x24c..0x250].copy_from_slice(&u32::try_from(root.len()).unwrap().to_le_bytes());
    for (offset, value) in [
        (0x810, 1_u32),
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
    assert!(position < 0xb00);
    bytes
}

pub fn narrow(mut bytes: Vec<u8>) -> Vec<u8> {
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
