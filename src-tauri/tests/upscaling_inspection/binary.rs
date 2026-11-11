use super::*;

#[test]
fn malformed_and_oversize_candidates_never_become_binary_evidence() {
    // Given a corrupt candidate and a sparse DLL larger than the inspection bound.
    let root = TempDir::new().unwrap();
    fs::write(root.path().join("amd_fidelityfx_dx12.dll"), b"not a PE").unwrap();
    let oversized = fs::File::create(root.path().join("nvngx_dlss.dll")).unwrap();
    oversized.set_len(MAX_DLL_BYTES + 1).unwrap();

    // When candidate inventory is inspected without executing any DLL.
    let result = inspect::scan(root.path());

    // Then neither filename becomes architecture/version/hash evidence.
    assert_eq!(result.inventory.scan, ScanCompleteness::Partial);
    assert_eq!(result.inventory.libraries.len(), 2);
    for library in &result.inventory.libraries {
        assert_eq!(library.machine, None);
        assert_eq!(library.file_version, None);
        assert!(library.evidence.contains(&InspectionEvidence::Inconclusive));
    }
    assert_eq!(result.inventory.libraries[1].sha256, None);
    assert_eq!(result.inventory.embedded_fsr, EmbeddedFsr::Unknown);
}

#[test]
fn malformed_export_targets_are_not_api_evidence() {
    // Given a name-table entry whose ordinal cannot designate any function.
    let mut bytes =
        common::versioned_export_dll(true, &["ffxCreateContext"], "amd_fidelityfx_dx12.dll");
    bytes[0x414..0x418].copy_from_slice(&0_u32.to_le_bytes());

    // When the malformed export directory is inspected.
    let metadata = inspect::inspect_bytes(&bytes);

    // Then a plausible string alone cannot prove an exported API.
    assert!(!metadata.complete);
    assert!(
        metadata
            .evidence
            .contains(&InspectionEvidence::Inconclusive)
    );
    assert!(
        !metadata
            .evidence
            .iter()
            .any(|e| matches!(e, InspectionEvidence::PeExports(_)))
    );
}

#[test]
fn out_of_bounds_export_addresses_are_not_api_evidence() {
    // Given an export name/ordinal with a symbol RVA outside the PE image.
    let mut bytes =
        common::versioned_export_dll(true, &["ffxCreateContext"], "amd_fidelityfx_dx12.dll");
    bytes[0x480..0x484].copy_from_slice(&0xfffffff0_u32.to_le_bytes());

    // When the complete export structure is inspected.
    let metadata = inspect::inspect_bytes(&bytes);

    // Then a name with no addressable symbol is inconclusive, not API proof.
    assert!(!metadata.complete);
    assert!(
        !metadata
            .evidence
            .iter()
            .any(|e| matches!(e, InspectionEvidence::PeExports(_)))
    );
}

#[test]
fn truncated_and_out_of_bounds_pe_tables_remain_inconclusive() {
    // Given truncated PE headers and oversized export-name counts.
    let bytes =
        common::versioned_export_dll(true, &["ffxCreateContext"], "amd_fidelityfx_dx12.dll");
    let mut invalid_exports = bytes.clone();
    invalid_exports[0x418..0x41c].copy_from_slice(&u32::MAX.to_le_bytes());

    // When each malformed binary is parsed through the bounded reader.
    let truncated: Vec<_> = (0..0x200)
        .map(|length| inspect::inspect_bytes(&bytes[..length]))
        .collect();
    let invalid = inspect::inspect_bytes(&invalid_exports);

    // Then missing structural evidence is never presented as a measured architecture/API.
    assert!(truncated.iter().all(|metadata| !metadata.complete));
    assert!(!invalid.complete);
    assert!(invalid.evidence.contains(&InspectionEvidence::Inconclusive));
}
