use super::*;
use crate::upscaling::paths::{CapturedEntry, PublicationReceipt, StagedEntry};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Original {
    pub schema_version: SchemaVersion,
    pub installation: InstallationIdentity,
    pub authority: EntryAuthority,
    pub snapshot: EntrySnapshot,
    pub component: ComponentKind,
    pub version: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Intent {
    pub schema_version: SchemaVersion,
    pub operation: Sha256Digest,
    pub authority: EntryAuthority,
    pub before: EntrySnapshot,
    pub after: EntrySnapshot,
    pub component: ComponentKind,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stage {
    pub path: AbsolutePathBytes,
    pub identity: FilesystemIdentity,
}

impl Stage {
    pub fn from_stage(stage: &StagedEntry) -> Self {
        Self {
            path: stage.path().clone(),
            identity: stage.identity().clone(),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    state: SwapState,
    staging_path: AbsolutePathBytes,
    published_identity: Option<FilesystemIdentity>,
    displaced_identity: Option<FilesystemIdentity>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Restored {
    pub authority: EntryAuthority,
    pub snapshot: EntrySnapshot,
}

pub(super) fn save_receipt(
    store: &Store,
    name: &str,
    receipt: PublicationReceipt,
) -> Result<SwapState> {
    let state = match receipt.status {
        PublicationStatus::Verified => SwapState::Managed,
        PublicationStatus::ConflictRetained | PublicationStatus::RecoveryNeeded => {
            SwapState::RecoveryNeeded
        }
    };
    store.write_json(
        name,
        &Receipt {
            state,
            staging_path: receipt.staging_path,
            published_identity: receipt.published_identity,
            displaced_identity: receipt.displaced_identity,
        },
    )?;
    Ok(state)
}

pub(super) fn latest(ledger: &Store) -> Result<Option<(u64, Store)>> {
    let Some(operations) = ledger.child("operations", false)? else {
        return Ok(None);
    };
    let mut last = None;
    for name in operations.names()? {
        let number = name.parse::<u64>().map_err(|_| UpscalingError::Integrity)?;
        if number == 0 || name != format!("{number:020}") {
            return Err(UpscalingError::Integrity);
        }
        last = Some(last.map_or(number, |old: u64| old.max(number)));
    }
    last.map(|number| {
        let directory = operations
            .child(&format!("{number:020}"), false)?
            .ok_or(UpscalingError::Integrity)?;
        Ok((number, directory))
    })
    .transpose()
}

pub(super) fn original(
    ledger: &Store,
    root: &AnchoredRoot,
    authority: &EntryAuthority,
) -> Result<Original> {
    let original: Original = ledger
        .json("original.json")?
        .ok_or(UpscalingError::RecoveryNeeded)?;
    if original.installation != *root.identity()
        || original.authority.relative_path != authority.relative_path
        || original.authority.parent != authority.parent
    {
        return Err(UpscalingError::Conflict);
    }
    validate::regular(&original.snapshot)?;
    validate::filename(original.component)?;
    Ok(original)
}

pub(super) fn original_bytes(ledger: &Store, original: &Original) -> Result<Vec<u8>> {
    let bytes = ledger
        .read("original.dll", MAX_DLL_BYTES)?
        .ok_or(UpscalingError::Integrity)?;
    if Sha256Digest::of_bytes(&bytes) != *validate::regular(&original.snapshot)?.0 {
        return Err(UpscalingError::Integrity);
    }
    validate::pe(&bytes, original.component)?;
    Ok(bytes)
}

pub(super) fn state(
    operation: &Store,
    original: &Original,
    authority: &EntryAuthority,
    current: &CapturedEntry,
) -> Result<SwapState> {
    if let Some(restored) = operation.json::<Restored>("restored.json")? {
        return Ok(
            if restored.snapshot == original.snapshot
                && restored.authority == *authority
                && current.snapshot == original.snapshot
            {
                SwapState::Restored
            } else {
                SwapState::Conflict
            },
        );
    }
    if operation
        .read("restore-intent.json", 1024 * 1024)?
        .is_some()
    {
        return Ok(SwapState::RecoveryNeeded);
    }
    let Some(intent) = operation.json::<Intent>("intent.json")? else {
        return Ok(SwapState::RecoveryNeeded);
    };
    let Some(receipt) = operation.json::<Receipt>("applied.json")? else {
        return Ok(SwapState::RecoveryNeeded);
    };
    let stage: Stage = operation
        .json("stage.json")?
        .ok_or(UpscalingError::RecoveryNeeded)?;
    if receipt.state != SwapState::Managed {
        return Ok(SwapState::RecoveryNeeded);
    }
    Ok(
        if current.identity.as_ref() == Some(&stage.identity)
            && receipt.published_identity.as_ref() == Some(&stage.identity)
            && receipt.displaced_identity == intent.authority.entry
            && stage.path == receipt.staging_path
            && current.snapshot == intent.after
            && authority.parent == intent.authority.parent
        {
            SwapState::Managed
        } else {
            SwapState::Conflict
        },
    )
}

impl SwapManager {
    pub(super) fn ledger(
        &self,
        root: &AnchoredRoot,
        authority: &EntryAuthority,
        create: bool,
    ) -> Result<Option<Store>> {
        let Some(components) = self.data.child("components", create)? else {
            return Ok(None);
        };
        components.child(
            validate::key(root.identity(), &authority.relative_path).as_str(),
            create,
        )
    }

    pub(super) fn management(
        &self,
        root: &AnchoredRoot,
        authority: &EntryAuthority,
        current: &CapturedEntry,
    ) -> Result<(SwapState, Option<String>)> {
        let Some(ledger) = self.ledger(root, authority, false)? else {
            return Ok((SwapState::Unmanaged, None));
        };
        let original = original(&ledger, root, authority)?;
        let Some((_, operation)) = latest(&ledger)? else {
            return Ok((SwapState::RecoveryNeeded, original.version));
        };
        Ok((
            state(&operation, &original, authority, current)?,
            original.version,
        ))
    }
}
