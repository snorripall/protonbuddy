use super::*;
use crate::upscaling::artifacts::{CatalogPackage, catalog};

pub const PACKAGE_ID: &str = "optiscaler-v0.9.4";
pub const REVISION: &str = "7534ad00bf9e590eedb99e8dd9fd8c89dae3654f";
pub const ARCHIVE_SHA256: &str = "575cb4df866116093df75af607e37fd70e10f5163e0f23fd5c804142e80ef0ad";
const INI_SHA256: &str = "6d7ed07e2e9df3d611b6f59047716bcbc0b67834296b8e4414816189b1233aa7";

pub(super) fn pinned() -> Result<CatalogPackage, UpscalingError> {
    let package = catalog()?
        .packages
        .into_iter()
        .find(|package| package.id == PACKAGE_ID)
        .ok_or(UpscalingError::Integrity)?;
    if package.revision != REVISION
        || package.source.sha256.as_str() != ARCHIVE_SHA256
        || package.source.size != 55_016_448
    {
        return Err(UpscalingError::Integrity);
    }
    Ok(package)
}

/// Validate the actual release INI, not same-revision source or current master.
/// # Errors
/// Refuses any byte drift, including comments/defaults or line endings.
pub fn verify_bundle_configuration(bytes: &[u8]) -> Result<(), UpscalingError> {
    if Sha256Digest::of_bytes(bytes).as_str() != INI_SHA256 {
        return Err(UpscalingError::Integrity);
    }
    Ok(())
}

pub(super) fn payloads(
    package: &ValidatedPackage,
) -> Result<BTreeMap<String, Vec<u8>>, UpscalingError> {
    let expected = pinned()?;
    let audit = package.audit();
    if audit.package_id.as_deref() != Some(PACKAGE_ID)
        || audit.container_sha256.as_ref().map(Sha256Digest::as_str) != Some(ARCHIVE_SHA256)
        || !audit.conflicts.is_empty()
        || !audit.missing_notices.is_empty()
        || Some(audit.entry_count) != expected.archive_entry_count
        || Some(audit.declared_bytes) != expected.archive_declared_bytes
    {
        return Err(UpscalingError::Integrity);
    }
    let mut payloads = BTreeMap::new();
    for member in expected.members.iter().filter(|member| member.materialize) {
        let bytes = package.read_member(&member.destination)?;
        if Sha256Digest::of_bytes(&bytes) != member.sha256
            || u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)? != member.size
        {
            return Err(UpscalingError::Integrity);
        }
        payloads.insert(member.destination.clone(), bytes);
    }
    for notice in &expected.licenses {
        if let Some(source) = &notice.supplemental {
            let bytes = package.read_member(&notice.path)?;
            if Sha256Digest::of_bytes(&bytes) != source.sha256
                || u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)? != source.size
            {
                return Err(UpscalingError::Integrity);
            }
            payloads.insert(notice.path.clone(), bytes);
        }
    }
    verify_bundle_configuration(
        payloads
            .get("OptiScaler.ini")
            .ok_or(UpscalingError::Integrity)?,
    )?;
    Ok(payloads)
}
