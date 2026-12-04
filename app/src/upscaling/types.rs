//! Public reporting is deliberately separate from local, lossless mutation records.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_DLL_BYTES: u64 = 128 * 1024 * 1024;
pub const MAX_PACKAGE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_ARCHIVE_ENTRIES: usize = 20_000;
pub const MAX_DECLARED_EXPANSION_BYTES: u64 = 4 * 1024 * 1024 * 1024;
pub const MAX_MATERIALIZED_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_7Z_DECODER_MEMORY_BYTES: u64 = 128 * 1024 * 1024;
pub const PRIVATE_DIRECTORY_MODE: u32 = 0o700;
pub const PRIVATE_FILE_MODE: u32 = 0o600;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct SchemaVersion;

impl TryFrom<u32> for SchemaVersion {
    type Error = UpscalingError;

    fn try_from(value: u32) -> Result<Self, Self::Error> {
        match value {
            SCHEMA_VERSION => Ok(Self),
            version => Err(UpscalingError::UnsupportedSchema(version)),
        }
    }
}

impl From<SchemaVersion> for u32 {
    fn from(_: SchemaVersion) -> Self {
        SCHEMA_VERSION
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Sha256Digest(String);

impl TryFrom<String> for Sha256Digest {
    type Error = UpscalingError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(UpscalingError::InvalidInput);
        }
        Ok(Self(value))
    }
}

impl From<Sha256Digest> for String {
    fn from(value: Sha256Digest) -> Self {
        value.0
    }
}

impl Sha256Digest {
    pub fn of_bytes(bytes: &[u8]) -> Self {
        Self(format!("{:x}", Sha256::digest(bytes)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateId(pub Sha256Digest);

impl CandidateId {
    /// Bind a scan-local candidate to lossless path bytes and its component.
    pub fn for_path(scan_id: &Sha256Digest, path: &[u8], component: ComponentKind) -> Self {
        let mut hash = Sha256::new();
        hash.update(scan_id.as_str().as_bytes());
        hash.update([component.identity_tag()]);
        hash.update(path);
        Self(Sha256Digest(format!("{:x}", hash.finalize())))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ComponentKind {
    DlssSuperResolution,
    DlssFrameGeneration,
    DlssRayReconstruction,
    FsrLegacyCandidate,
    FsrSharedCandidate,
    FsrMonolithicApi,
    FsrLoader,
    FsrUpscalerProvider,
    FsrFrameGenerationProvider,
    OtherAmdEffect,
}

impl ComponentKind {
    const fn identity_tag(self) -> u8 {
        match self {
            Self::DlssSuperResolution => 0,
            Self::DlssFrameGeneration => 1,
            Self::DlssRayReconstruction => 2,
            Self::FsrLegacyCandidate => 3,
            Self::FsrSharedCandidate => 4,
            Self::FsrMonolithicApi => 5,
            Self::FsrLoader => 6,
            Self::FsrUpscalerProvider => 7,
            Self::FsrFrameGenerationProvider => 8,
            Self::OtherAmdEffect => 9,
        }
    }

    pub const fn can_manage(self) -> bool {
        match self {
            Self::FsrLegacyCandidate | Self::FsrSharedCandidate | Self::OtherAmdEffect => false,
            Self::DlssSuperResolution
            | Self::DlssFrameGeneration
            | Self::DlssRayReconstruction
            | Self::FsrMonolithicApi
            | Self::FsrLoader
            | Self::FsrUpscalerProvider
            | Self::FsrFrameGenerationProvider => true,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScanCompleteness {
    #[default]
    Unscanned,
    Complete,
    Partial,
    Unavailable,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", content = "evidence", rename_all = "snake_case")]
pub enum EmbeddedFsr {
    #[default]
    Unknown,
    Sourced(Evidence),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SavedSelection {
    #[default]
    Unknown,
    Disabled,
    Dlaa,
    Dlss,
    Fsr,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum ConversionState {
    #[default]
    Unknown,
    NotConfigured,
    Configured {
        input: Upscaler,
        output: Upscaler,
        backend: Backend,
    },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstallationState {
    #[default]
    Unknown,
    Unmanaged,
    Managed,
    InstalledNeedsConfiguration,
    RecoveryNeeded,
    Conflict,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuntimeObservation {
    #[default]
    NotObserved,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Inventory {
    pub scan: ScanCompleteness,
    pub scan_id: Option<Sha256Digest>,
    pub libraries: Vec<LibraryComponent>,
    pub issues: Vec<String>,
    pub embedded_fsr: EmbeddedFsr,
    pub saved_selection: SavedSelection,
    pub conversion: ConversionState,
    pub installation: InstallationState,
    pub runtime: RuntimeObservation,
}

impl Inventory {
    /// A legacy absent cache value is unscanned, not proof of absent support.
    pub fn from_cached(value: Option<Self>) -> Self {
        value.unwrap_or_default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryComponent {
    pub id: CandidateId,
    /// Display only. This string must never authorize filesystem access.
    pub relative_display_path: String,
    pub component: ComponentKind,
    pub machine: Option<u16>,
    pub file_version: Option<String>,
    pub sha256: Option<Sha256Digest>,
    pub evidence: Vec<InspectionEvidence>,
    pub managed: InstallationState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum InspectionEvidence {
    FilenameCandidate,
    PeExports(Vec<String>),
    OriginalFilename(String),
    CatalogDigest(Sha256Digest),
    Inconclusive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Upscaler {
    Dlss,
    Fsr,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsApi {
    Dx11,
    Dx12,
    Vulkan,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Backend {
    NativeDlss,
    Fsr22,
    Fsr31,
    Fsr4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OperationKind {
    NativeUpdate,
    Optiscaler,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompatibilityStatus {
    Compatible,
    Incompatible,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EvidenceKind {
    VendorDocumentation,
    CommunityReport,
    BinaryInspection,
    LocalImport,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub source_url: Option<String>,
    pub checked_date: String,
    pub kind: EvidenceKind,
    pub app_id: Option<u32>,
    pub exact_title: Option<String>,
    pub build_id: Option<u32>,
    pub operation: OperationKind,
    pub input: Option<Upscaler>,
    pub component: Option<ComponentKind>,
    pub backend: Option<Backend>,
    pub api: Option<GraphicsApi>,
    pub platform: String,
    pub environment_conditions: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CompatibilityAssessment {
    pub status: CompatibilityStatus,
    pub reasons: Vec<String>,
    pub evidence: Vec<Evidence>,
    pub prerequisites: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InspectResponse {
    pub schema_version: SchemaVersion,
    pub app_id: u32,
    #[serde(default)]
    pub inventory: Inventory,
    pub compatibility: Vec<CompatibilityAssessment>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "component", rename_all = "snake_case")]
pub enum GameEntryRole {
    Library(ComponentKind),
    MiddlewareProxy,
    MiddlewareConfiguration,
    Provider,
    Data,
    License,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WineLoadOrder {
    NativeThenBuiltin,
    BuiltinThenNative,
    NativeOnly,
    BuiltinOnly,
    Disabled,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct LoaderName(String);

impl TryFrom<String> for LoaderName {
    type Error = UpscalingError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        if value.is_empty()
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
        {
            return Err(UpscalingError::InvalidInput);
        }
        Ok(Self(value))
    }
}

impl From<LoaderName> for String {
    fn from(value: LoaderName) -> Self {
        value.0
    }
}

/// A preview contains no raw filesystem path, identity, staging or journal authority.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ResourceSummary {
    GameEntry {
        relative_display_path: String,
        role: GameEntryRole,
        before: EntrySummary,
        after: EntrySummary,
    },
    OwnedWineRule {
        steam_user: String,
        loader: LoaderName,
        before: Option<WineLoadOrder>,
        after: Option<WineLoadOrder>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EntrySummary {
    Absent,
    RegularFile { sha256: Sha256Digest, mode: u32 },
    Symlink { referent_sha256: Sha256Digest },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanSummary {
    pub schema_version: SchemaVersion,
    pub plan_id: Sha256Digest,
    pub app_id: u32,
    pub operation: OperationKind,
    pub resources: Vec<ResourceSummary>,
    pub compatibility: CompatibilityAssessment,
    pub experimental_acknowledged: bool,
    pub offline_acknowledged: bool,
    pub guidance: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JournalState {
    Preparing,
    Prepared,
    Applying,
    Active,
    Restoring,
    Restored,
    RecoveryNeeded,
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum RestoreTarget {
    UndoLast,
    OriginalGeneration { snapshot_id: Sha256Digest },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationResult {
    pub schema_version: SchemaVersion,
    pub operation_id: Sha256Digest,
    pub state: JournalState,
    pub installation: InstallationState,
    pub resources: Vec<ResourceSummary>,
    pub restore_target: Option<RestoreTarget>,
    pub runtime: RuntimeObservation,
}

/// Lossless local path bytes. No conversion from a public display path exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<u8>", into = "Vec<u8>")]
pub struct RelativePathBytes(Vec<u8>);

impl TryFrom<Vec<u8>> for RelativePathBytes {
    type Error = UpscalingError;

    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        if value.is_empty()
            || value.contains(&0)
            || value.contains(&b'\\')
            || value.contains(&b':')
            || value
                .split(|byte| *byte == b'/')
                .any(|part| part.is_empty() || part == b"." || part == b"..")
        {
            return Err(UpscalingError::UnsafePath);
        }
        Ok(Self(value))
    }
}

impl From<RelativePathBytes> for Vec<u8> {
    fn from(value: RelativePathBytes) -> Self {
        value.0
    }
}

impl RelativePathBytes {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<u8>", into = "Vec<u8>")]
pub struct AbsolutePathBytes(Vec<u8>);

impl TryFrom<Vec<u8>> for AbsolutePathBytes {
    type Error = UpscalingError;

    fn try_from(value: Vec<u8>) -> Result<Self, Self::Error> {
        match value.strip_prefix(b"/") {
            Some(relative) => {
                RelativePathBytes::try_from(relative.to_vec())?;
                Ok(Self(value))
            }
            None => Err(UpscalingError::UnsafePath),
        }
    }
}

impl From<AbsolutePathBytes> for Vec<u8> {
    fn from(value: AbsolutePathBytes) -> Self {
        value.0
    }
}

impl AbsolutePathBytes {
    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FilesystemIdentity {
    pub device: u64,
    pub inode: u64,
}

/// Local identity includes resolved root bytes and filesystem identity, not app ID alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallationIdentity {
    pub app_id: u32,
    pub resolved_root: AbsolutePathBytes,
    pub filesystem: FilesystemIdentity,
}

impl InstallationIdentity {
    pub fn id(&self) -> Sha256Digest {
        let mut hash = Sha256::new();
        hash.update(self.app_id.to_le_bytes());
        hash.update(self.filesystem.device.to_le_bytes());
        hash.update(self.filesystem.inode.to_le_bytes());
        hash.update(self.resolved_root.as_bytes());
        Sha256Digest(format!("{:x}", hash.finalize()))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EntryAuthority {
    pub relative_path: RelativePathBytes,
    pub parent: FilesystemIdentity,
    pub entry: Option<FilesystemIdentity>,
}

/// Local snapshot objects contain file bytes only; shared VDF is not an object resource.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum EntrySnapshot {
    Absent,
    RegularFile {
        object: Sha256Digest,
        mode: u32,
    },
    Symlink {
        raw_link_text: Vec<u8>,
        referent_object: Sha256Digest,
        referent_identity: FilesystemIdentity,
        mode: u32,
    },
}

impl EntrySnapshot {
    pub fn summary(&self) -> EntrySummary {
        match self {
            Self::Absent => EntrySummary::Absent,
            Self::RegularFile { object, mode } => EntrySummary::RegularFile {
                sha256: object.clone(),
                mode: *mode,
            },
            Self::Symlink {
                referent_object, ..
            } => EntrySummary::Symlink {
                referent_sha256: referent_object.clone(),
            },
        }
    }
}

/// These records are local storage contracts, never public response DTOs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum TransactionResource {
    GameEntry {
        authority: EntryAuthority,
        role: GameEntryRole,
        original: EntrySnapshot,
        before: EntrySnapshot,
        after: EntrySnapshot,
    },
    OwnedWineRule {
        config_path: AbsolutePathBytes,
        config_identity: FilesystemIdentity,
        steam_user: String,
        app_id: u32,
        loader: LoaderName,
        before: Option<WineLoadOrder>,
        after: Option<WineLoadOrder>,
    },
}

impl TransactionResource {
    pub fn summary(&self) -> ResourceSummary {
        match self {
            Self::GameEntry {
                authority,
                role,
                before,
                after,
                ..
            } => ResourceSummary::GameEntry {
                relative_display_path: String::from_utf8_lossy(authority.relative_path.as_bytes())
                    .into_owned(),
                role: *role,
                before: before.summary(),
                after: after.summary(),
            },
            Self::OwnedWineRule {
                steam_user,
                loader,
                before,
                after,
                ..
            } => ResourceSummary::OwnedWineRule {
                steam_user: steam_user.clone(),
                loader: loader.clone(),
                before: *before,
                after: *after,
            },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EnvironmentFingerprint {
    pub graphics_api: Option<GraphicsApi>,
    pub gpu: Option<String>,
    pub proton: Option<String>,
    pub manifest_sha256: Sha256Digest,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MutationAuthority {
    pub installation: InstallationIdentity,
    pub build_id: Option<u32>,
    pub environment: EnvironmentFingerprint,
    pub package_hashes: Vec<Sha256Digest>,
    pub selected_candidates: Vec<CandidateId>,
    pub experimental_acknowledged: bool,
    pub offline_acknowledged: bool,
}

/// Stored plans require authority; public previews cannot be deserialized into one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "StoredPlan")]
pub struct OperationPlan {
    pub schema_version: SchemaVersion,
    pub plan_id: Sha256Digest,
    pub operation: OperationKind,
    pub compatibility: CompatibilityAssessment,
    pub resources: Vec<TransactionResource>,
    pub guidance: Vec<String>,
    pub(crate) authority: MutationAuthority,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct StoredPlan {
    schema_version: SchemaVersion,
    plan_id: Sha256Digest,
    operation: OperationKind,
    compatibility: CompatibilityAssessment,
    resources: Vec<TransactionResource>,
    guidance: Vec<String>,
    authority: Option<MutationAuthority>,
}

impl TryFrom<StoredPlan> for OperationPlan {
    type Error = UpscalingError;

    fn try_from(value: StoredPlan) -> Result<Self, Self::Error> {
        let plan = Self {
            schema_version: value.schema_version,
            plan_id: value.plan_id,
            operation: value.operation,
            compatibility: value.compatibility,
            resources: value.resources,
            guidance: value.guidance,
            authority: value
                .authority
                .ok_or(UpscalingError::MissingMutationAuthority)?,
        };
        plan.validate_contract()?;
        Ok(plan)
    }
}

impl OperationPlan {
    /// Validate data shape only. Filesystem/process checks belong to the mutation engine.
    pub fn validate_contract(&self) -> Result<(), UpscalingError> {
        if self.resources.is_empty()
            || self.authority.package_hashes.is_empty()
            || self.authority.selected_candidates.is_empty()
        {
            return Err(UpscalingError::MissingMutationAuthority);
        }
        match self.compatibility.status {
            CompatibilityStatus::Incompatible => return Err(UpscalingError::Incompatible),
            CompatibilityStatus::Unknown if !self.authority.experimental_acknowledged => {
                return Err(UpscalingError::Incompatible);
            }
            CompatibilityStatus::Compatible | CompatibilityStatus::Unknown => {}
        }
        if self.operation == OperationKind::Optiscaler && !self.authority.offline_acknowledged {
            return Err(UpscalingError::InvalidInput);
        }
        for resource in &self.resources {
            match resource {
                TransactionResource::GameEntry {
                    role,
                    before,
                    after,
                    authority,
                    ..
                } => {
                    match (before, authority.entry.as_ref()) {
                        (EntrySnapshot::Absent, None)
                        | (
                            EntrySnapshot::RegularFile { .. } | EntrySnapshot::Symlink { .. },
                            Some(_),
                        ) => {}
                        _ => return Err(UpscalingError::InvalidResource),
                    }
                    match role {
                        GameEntryRole::Library(component) if !component.can_manage() => {
                            return Err(UpscalingError::InvalidComponent);
                        }
                        GameEntryRole::Library(_) => {}
                        GameEntryRole::MiddlewareProxy
                        | GameEntryRole::MiddlewareConfiguration
                        | GameEntryRole::Provider
                        | GameEntryRole::Data
                        | GameEntryRole::License => {
                            if self.operation == OperationKind::NativeUpdate {
                                return Err(UpscalingError::InvalidResource);
                            }
                        }
                    }
                    if self.operation == OperationKind::NativeUpdate
                        && (matches!(before, EntrySnapshot::Absent)
                            || matches!(after, EntrySnapshot::Absent))
                    {
                        return Err(UpscalingError::InvalidResource);
                    }
                }
                TransactionResource::OwnedWineRule { app_id, .. } => {
                    if self.operation == OperationKind::NativeUpdate
                        || *app_id != self.authority.installation.app_id
                    {
                        return Err(UpscalingError::InvalidResource);
                    }
                }
            }
        }
        Ok(())
    }

    pub fn summary(&self) -> PlanSummary {
        PlanSummary {
            schema_version: self.schema_version,
            plan_id: self.plan_id.clone(),
            app_id: self.authority.installation.app_id,
            operation: self.operation,
            resources: self
                .resources
                .iter()
                .map(TransactionResource::summary)
                .collect(),
            compatibility: self.compatibility.clone(),
            experimental_acknowledged: self.authority.experimental_acknowledged,
            offline_acknowledged: self.authority.offline_acknowledged,
            guidance: self.guidance.clone(),
        }
    }

    pub fn authority(&self) -> &MutationAuthority {
        &self.authority
    }

    /// Compare a fresh binding, never authorize mutation from a cached preview.
    pub fn check_fresh_binding(&self, fresh: &MutationAuthority) -> Result<(), UpscalingError> {
        if self.authority != *fresh {
            return Err(UpscalingError::StalePlan);
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnedDirectory {
    pub relative_path: RelativePathBytes,
    pub prior_absent: bool,
    pub identity: FilesystemIdentity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicationAction {
    Exchange,
    NoReplace,
    Restore,
    Escrow,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PublicationRecord {
    pub resource_index: usize,
    pub action: PublicationAction,
    pub staging_path: AbsolutePathBytes,
    pub staging_identity: FilesystemIdentity,
    pub escrow_path: AbsolutePathBytes,
    pub displaced_identity: Option<FilesystemIdentity>,
    pub published_identity: Option<FilesystemIdentity>,
    pub completed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OriginalGeneration {
    pub snapshot_id: Sha256Digest,
    pub build_id: Option<u32>,
    pub resources: Vec<TransactionResource>,
}

/// Manifest retains every first-observed original generation, including after restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallationManifest {
    pub schema_version: SchemaVersion,
    pub installation: InstallationIdentity,
    pub originals: Vec<OriginalGeneration>,
    pub operations: Vec<Sha256Digest>,
}

/// Private durable journal: no full Steam VDF or full launch-options payload field exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperationRecord {
    pub schema_version: SchemaVersion,
    pub operation_id: Sha256Digest,
    pub plan: OperationPlan,
    pub original_generation: Sha256Digest,
    pub before_snapshot: Sha256Digest,
    pub state: JournalState,
    pub restore_target: Option<RestoreTarget>,
    pub publications: Vec<PublicationRecord>,
    pub introduced_directories: Vec<OwnedDirectory>,
}

/// Storage paths only; opening, locking and durable publication are separate tasks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageLayout {
    pub data_root: PathBuf,
    pub cache_root: PathBuf,
}

impl StorageLayout {
    pub fn resolve(
        data_home: Option<&Path>,
        cache_home: Option<&Path>,
    ) -> Result<Self, UpscalingError> {
        let data = data_home.ok_or(UpscalingError::DataDirectoryUnavailable)?;
        let cache = cache_home.ok_or(UpscalingError::DataDirectoryUnavailable)?;
        if !data.is_absolute() || !cache.is_absolute() {
            return Err(UpscalingError::UnsafePath);
        }
        Ok(Self {
            data_root: data.join("protonbuddy/upscaling"),
            cache_root: cache.join("protonbuddy/upscaling"),
        })
    }

    pub fn object(&self, digest: &Sha256Digest) -> PathBuf {
        self.data_root.join("objects").join(digest.as_str())
    }

    pub fn installation(&self, identity: &InstallationIdentity) -> PathBuf {
        self.data_root
            .join("installations")
            .join(identity.id().as_str())
    }

    pub fn manifest(&self, identity: &InstallationIdentity) -> PathBuf {
        self.installation(identity).join("manifest.json")
    }

    pub fn lock(&self, identity: &InstallationIdentity) -> PathBuf {
        self.installation(identity).join("lock")
    }

    pub fn journal(&self, identity: &InstallationIdentity, operation: &Sha256Digest) -> PathBuf {
        self.installation(identity)
            .join("operations")
            .join(format!("{}.json", operation.as_str()))
    }

    pub fn downloads(&self) -> PathBuf {
        self.cache_root.join("downloads")
    }
}

#[derive(Debug)]
pub enum UpscalingError {
    UnsupportedSchema(u32),
    InvalidInput,
    InvalidComponent,
    InvalidResource,
    MissingMutationAuthority,
    UnsafePath,
    Integrity,
    Incompatible,
    StalePlan,
    Conflict,
    RecoveryNeeded,
    DataDirectoryUnavailable,
    Io(std::io::Error),
}

impl UpscalingError {
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::UnsupportedSchema(_)
            | Self::InvalidInput
            | Self::InvalidComponent
            | Self::InvalidResource
            | Self::MissingMutationAuthority
            | Self::UnsafePath
            | Self::Integrity
            | Self::Incompatible => 2,
            Self::StalePlan | Self::Conflict => 3,
            Self::RecoveryNeeded | Self::DataDirectoryUnavailable | Self::Io(_) => 4,
        }
    }
}

impl std::fmt::Display for UpscalingError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::UnsupportedSchema(_) => "unsupported upscaling schema version",
            Self::InvalidInput => "invalid upscaling input",
            Self::InvalidComponent => "component is not eligible for management",
            Self::InvalidResource => "resource does not match the operation",
            Self::MissingMutationAuthority => "mutation authority is missing",
            Self::UnsafePath => "unsafe resource path",
            Self::Integrity => "resource integrity validation failed",
            Self::Incompatible => "operation is incompatible or requires acknowledgment",
            Self::StalePlan => "operation plan is stale",
            Self::Conflict => "resource ownership conflict",
            Self::RecoveryNeeded => "operation needs recovery",
            Self::DataDirectoryUnavailable => "application data directory is unavailable",
            Self::Io(_) => "upscaling I/O failed",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for UpscalingError {}

impl From<std::io::Error> for UpscalingError {
    fn from(error: std::io::Error) -> Self {
        Self::Io(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn digest(value: &[u8]) -> Sha256Digest {
        Sha256Digest::of_bytes(value)
    }

    fn identity() -> FilesystemIdentity {
        FilesystemIdentity {
            device: 4,
            inode: 20,
        }
    }

    fn installation() -> InstallationIdentity {
        InstallationIdentity {
            app_id: 12345,
            resolved_root: AbsolutePathBytes::try_from(b"/fixture/game".to_vec()).unwrap(),
            filesystem: identity(),
        }
    }

    fn game_entry() -> TransactionResource {
        TransactionResource::GameEntry {
            authority: EntryAuthority {
                relative_path: RelativePathBytes::try_from(b"bin/nvngx_dlss.dll".to_vec()).unwrap(),
                parent: identity(),
                entry: Some(FilesystemIdentity {
                    device: 4,
                    inode: 21,
                }),
            },
            role: GameEntryRole::Library(ComponentKind::DlssSuperResolution),
            original: EntrySnapshot::RegularFile {
                object: digest(b"O"),
                mode: 0o644,
            },
            before: EntrySnapshot::RegularFile {
                object: digest(b"A"),
                mode: 0o644,
            },
            after: EntrySnapshot::RegularFile {
                object: digest(b"B"),
                mode: 0o644,
            },
        }
    }

    fn wine_rule() -> TransactionResource {
        TransactionResource::OwnedWineRule {
            config_path: AbsolutePathBytes::try_from(
                b"/fixture/steam/userdata/222/config/localconfig.vdf".to_vec(),
            )
            .unwrap(),
            config_identity: identity(),
            steam_user: "222".to_owned(),
            app_id: 12345,
            loader: LoaderName::try_from("dxgi".to_owned()).unwrap(),
            before: None,
            after: Some(WineLoadOrder::NativeThenBuiltin),
        }
    }

    fn plan(operation: OperationKind) -> OperationPlan {
        OperationPlan {
            schema_version: SchemaVersion,
            plan_id: digest(b"plan"),
            operation,
            compatibility: CompatibilityAssessment {
                status: CompatibilityStatus::Unknown,
                reasons: vec!["fixture has no sourced game compatibility".to_owned()],
                evidence: Vec::new(),
                prerequisites: vec!["writers stopped".to_owned()],
            },
            resources: match operation {
                OperationKind::NativeUpdate => vec![game_entry()],
                OperationKind::Optiscaler => vec![game_entry(), wine_rule()],
            },
            guidance: Vec::new(),
            authority: MutationAuthority {
                installation: installation(),
                build_id: Some(40),
                environment: EnvironmentFingerprint {
                    graphics_api: None,
                    gpu: None,
                    proton: None,
                    manifest_sha256: digest(b"manifest"),
                },
                package_hashes: vec![digest(b"package")],
                selected_candidates: vec![CandidateId::for_path(
                    &digest(b"scan"),
                    b"bin/nvngx_dlss.dll",
                    ComponentKind::DlssSuperResolution,
                )],
                experimental_acknowledged: true,
                offline_acknowledged: true,
            },
        }
    }

    fn assert_roundtrip<T>(value: &T)
    where
        T: Serialize + serde::de::DeserializeOwned + PartialEq + std::fmt::Debug,
    {
        let json = serde_json::to_vec(value).unwrap();
        assert_eq!(serde_json::from_slice::<T>(&json).unwrap(), *value);
        let yaml = serde_yaml::to_string(value).unwrap();
        assert_eq!(serde_yaml::from_str::<T>(&yaml).unwrap(), *value);
    }

    #[test]
    fn public_responses_roundtrip_with_uncertainty_and_without_authority() {
        // Given an explicitly unobserved inventory and both private resource variants.
        let plan = plan(OperationKind::Optiscaler);
        let inspect = InspectResponse {
            schema_version: SchemaVersion,
            app_id: 12345,
            inventory: Inventory::default(),
            compatibility: vec![plan.compatibility.clone()],
        };
        let result = OperationResult {
            schema_version: SchemaVersion,
            operation_id: digest(b"operation"),
            state: JournalState::RecoveryNeeded,
            installation: InstallationState::RecoveryNeeded,
            resources: plan.summary().resources,
            restore_target: Some(RestoreTarget::OriginalGeneration {
                snapshot_id: digest(b"O"),
            }),
            runtime: RuntimeObservation::NotObserved,
        };
        // When public DTOs and local authority are serialized.
        let summary = plan.summary();
        let public = serde_json::json!({"inspect": inspect, "plan": summary, "result": result});
        let private = serde_json::to_value(&plan).unwrap();
        // Then public values roundtrip, with no private authority or shared profile payload.
        assert_roundtrip(&inspect);
        assert_roundtrip(&summary);
        assert_roundtrip(&result);
        for value in [&public["inspect"], &public["plan"], &public["result"]] {
            assert_eq!(value["schema_version"], 1);
        }
        assert_eq!(public["inspect"]["inventory"]["runtime"], "not_observed");
        assert_eq!(public["inspect"]["inventory"]["scan"], "unscanned");
        assert_eq!(
            public["inspect"]["inventory"]["embedded_fsr"]["state"],
            "unknown"
        );
        fn no_private_fields(value: &serde_json::Value) {
            match value {
                serde_json::Value::Object(fields) => {
                    for (key, value) in fields {
                        assert!(
                            ![
                                "authority",
                                "resolved_root",
                                "filesystem",
                                "config_path",
                                "config_identity",
                                "relative_path",
                                "raw_link_text",
                                "staging_path",
                                "escrow_path",
                                "launch_options",
                                "vdf",
                            ]
                            .contains(&key.as_str())
                        );
                        no_private_fields(value);
                    }
                }
                serde_json::Value::Array(values) => values.iter().for_each(no_private_fields),
                serde_json::Value::Null
                | serde_json::Value::Bool(_)
                | serde_json::Value::Number(_)
                | serde_json::Value::String(_) => {}
            }
        }
        no_private_fields(&public);
        assert!(private["authority"]["installation"]["resolved_root"].is_array());
        assert!(private["resources"][1]["config_path"].is_array());
        assert!(private["resources"][1].get("object").is_none());
        println!(
            "TASK1_PUBLIC_FIXTURE={}",
            serde_json::to_string(&public).unwrap()
        );
        println!(
            "TASK1_PRIVATE_FIXTURE={}",
            serde_json::to_string(&private).unwrap()
        );
        if let Some(directory) = std::env::var_os("TASK1_CONTRACT_FIXTURE_DIRECTORY") {
            let directory = Path::new(&directory);
            std::fs::write(
                directory.join("task-1-public-fixture.json"),
                serde_json::to_vec_pretty(&public).unwrap(),
            )
            .unwrap();
            std::fs::write(
                directory.join("task-1-private-fixture.json"),
                serde_json::to_vec_pretty(&private).unwrap(),
            )
            .unwrap();
        }
    }

    #[test]
    fn absent_inventory_remains_unscanned_when_legacy_data_is_loaded() {
        // Given an old record without inventory.
        let old = r#"{"schema_version":1,"app_id":12345,"compatibility":[]}"#;
        // When optional cache data and response defaults are loaded.
        let response: InspectResponse = serde_json::from_str(old).unwrap();
        let absent = Inventory::from_cached(None);
        // Then absent data is unscanned and all activation facts remain unknown.
        assert_eq!(response.inventory, absent);
        assert_eq!(absent.scan, ScanCompleteness::Unscanned);
        assert_eq!(absent.saved_selection, SavedSelection::Unknown);
        assert_eq!(absent.conversion, ConversionState::Unknown);
        assert_eq!(absent.installation, InstallationState::Unknown);
        assert_eq!(absent.runtime, RuntimeObservation::NotObserved);
    }

    #[test]
    fn discovery_and_compatibility_variants_roundtrip_independently() {
        // Given all component categories and explicit completeness/compatibility states.
        let components = [
            ComponentKind::DlssSuperResolution,
            ComponentKind::DlssFrameGeneration,
            ComponentKind::DlssRayReconstruction,
            ComponentKind::FsrLegacyCandidate,
            ComponentKind::FsrSharedCandidate,
            ComponentKind::FsrMonolithicApi,
            ComponentKind::FsrLoader,
            ComponentKind::FsrUpscalerProvider,
            ComponentKind::FsrFrameGenerationProvider,
            ComponentKind::OtherAmdEffect,
        ];
        let evidence = Evidence {
            source_url: Some("https://example.invalid/fixture".to_owned()),
            checked_date: "2026-10-11".to_owned(),
            kind: EvidenceKind::CommunityReport,
            app_id: Some(12345),
            exact_title: None,
            build_id: Some(40),
            operation: OperationKind::Optiscaler,
            input: Some(Upscaler::Dlss),
            component: Some(ComponentKind::DlssSuperResolution),
            backend: Some(Backend::Fsr31),
            api: Some(GraphicsApi::Dx12),
            platform: "linux".to_owned(),
            environment_conditions: Vec::new(),
        };
        // When components and independent state variants are encoded.
        for component in components {
            let library = LibraryComponent {
                id: CandidateId::for_path(&digest(b"scan"), b"bin/dll", component),
                relative_display_path: "bin/dll".to_owned(),
                component,
                machine: Some(0x8664),
                file_version: None,
                sha256: None,
                evidence: vec![
                    InspectionEvidence::FilenameCandidate,
                    InspectionEvidence::Inconclusive,
                ],
                managed: InstallationState::Unmanaged,
            };
            // Then numeric Machine, unknown FileVersion and every component survive.
            assert_roundtrip(&library);
            assert_eq!(serde_json::to_value(&library).unwrap()["machine"], 0x8664);
        }
        for scan in [
            ScanCompleteness::Unscanned,
            ScanCompleteness::Complete,
            ScanCompleteness::Partial,
            ScanCompleteness::Unavailable,
        ] {
            assert_roundtrip(&Inventory {
                scan,
                ..Inventory::default()
            });
        }
        for status in [
            CompatibilityStatus::Compatible,
            CompatibilityStatus::Incompatible,
            CompatibilityStatus::Unknown,
        ] {
            assert_roundtrip(&CompatibilityAssessment {
                status,
                reasons: vec!["fixture condition".to_owned()],
                evidence: vec![evidence.clone()],
                prerequisites: Vec::new(),
            });
        }
        assert_roundtrip(&RestoreTarget::UndoLast);
        assert_roundtrip(&RestoreTarget::OriginalGeneration {
            snapshot_id: digest(b"O"),
        });
    }

    #[test]
    fn malformed_schema_resource_component_and_authority_are_rejected() {
        // Given a valid concrete stored plan.
        let original = serde_json::to_value(plan(OperationKind::NativeUpdate)).unwrap();
        let mut malformed = Vec::new();
        for version in [0, 2, u32::MAX] {
            let mut value = original.clone();
            value["schema_version"] = version.into();
            malformed.push(value);
        }
        let mut value = original.clone();
        value.as_object_mut().unwrap().remove("authority");
        malformed.push(value);
        let mut value = original.clone();
        value["authority"]["package_hashes"] = serde_json::json!([]);
        malformed.push(value);
        let mut value = original.clone();
        value["resources"][0]["role"] =
            serde_json::json!({"kind":"library","component":"other_amd_effect"});
        malformed.push(value);
        let mut value = original.clone();
        value["resources"][0]["role"] = serde_json::json!({"kind":"middleware_proxy"});
        malformed.push(value);
        let mut value = original.clone();
        value["resources"][0]["role"] =
            serde_json::json!({"kind":"library","component":"invented_component"});
        malformed.push(value);
        let mut value = original.clone();
        value["resources"] = serde_json::json!([wine_rule()]);
        malformed.push(value);
        let mut value = original.clone();
        value["resources"][0]["before"] = serde_json::json!({"kind":"absent"});
        malformed.push(value);
        let mut value = original.clone();
        value["authority"]["experimental_acknowledged"] = false.into();
        malformed.push(value);
        let mut value = original.clone();
        value["compatibility"]["status"] = "incompatible".into();
        malformed.push(value);
        // When each invalid boundary value and a public summary are decoded.
        for value in malformed {
            // Then no invalid value becomes a mutation-capable plan.
            assert!(serde_json::from_value::<OperationPlan>(value).is_err());
        }
        assert!(
            serde_json::from_value::<OperationPlan>(
                serde_json::to_value(plan(OperationKind::NativeUpdate).summary()).unwrap(),
            )
            .is_err()
        );
        for version in [0, 2] {
            let value =
                serde_json::json!({"schema_version":version,"app_id":12345,"compatibility":[]});
            assert!(serde_json::from_value::<InspectResponse>(value).is_err());
        }
        assert!(serde_json::from_str::<ResourceSummary>(r#"{"kind":"owned_wine_rule","steam_user":"222","loader":"dxgi","before":null,"after":"native_then_builtin","component":"dlss_super_resolution"}"#).is_err());
    }

    #[test]
    fn game_entry_identity_matches_its_before_snapshot() {
        let mut cases = Vec::new();
        for before in [
            serde_json::json!({"kind":"regular_file","object":digest(b"A"),"mode":420}),
            serde_json::json!({
                "kind":"symlink",
                "raw_link_text":[98,105,110],
                "referent_object":digest(b"A"),
                "referent_identity":identity(),
                "mode":511
            }),
        ] {
            for entry in [None, Some(serde_json::Value::Null)] {
                let mut value = serde_json::to_value(plan(OperationKind::NativeUpdate)).unwrap();
                value["resources"][0]["before"] = before.clone();
                match &entry {
                    None => {
                        value["resources"][0]["authority"]
                            .as_object_mut()
                            .unwrap()
                            .remove("entry");
                    }
                    Some(entry) => value["resources"][0]["authority"]["entry"] = entry.clone(),
                }
                let result = serde_json::from_value::<OperationPlan>(value.clone());
                cases.push(serde_json::json!({
                    "operation": "native_update",
                    "before": value["resources"][0]["before"],
                    "entry_present": entry.is_some(),
                    "entry": entry,
                    "accepted": result.is_ok()
                }));
                assert!(result.is_err());
            }
        }

        let mut absent_conversion = serde_json::to_value(plan(OperationKind::Optiscaler)).unwrap();
        absent_conversion["resources"][0]["before"] = serde_json::json!({"kind":"absent"});
        absent_conversion["resources"][0]["authority"]["entry"] =
            serde_json::to_value(identity()).unwrap();
        let result = serde_json::from_value::<OperationPlan>(absent_conversion.clone());
        cases.push(serde_json::json!({
            "operation": "optiscaler",
            "before": absent_conversion["resources"][0]["before"],
            "entry": absent_conversion["resources"][0]["authority"]["entry"],
            "accepted": result.is_ok()
        }));
        assert!(result.is_err());

        for before in [
            serde_json::json!({"kind":"regular_file","object":digest(b"A"),"mode":420}),
            serde_json::json!({
                "kind":"symlink",
                "raw_link_text":[98,105,110],
                "referent_object":digest(b"A"),
                "referent_identity":identity(),
                "mode":511
            }),
        ] {
            let mut value = serde_json::to_value(plan(OperationKind::NativeUpdate)).unwrap();
            value["resources"][0]["before"] = before;
            let result = serde_json::from_value::<OperationPlan>(value.clone());
            cases.push(serde_json::json!({
                "operation": "native_update",
                "before": value["resources"][0]["before"],
                "entry": value["resources"][0]["authority"]["entry"],
                "accepted": result.is_ok()
            }));
            assert!(result.is_ok());
        }

        let mut valid_absent_conversion =
            serde_json::to_value(plan(OperationKind::Optiscaler)).unwrap();
        valid_absent_conversion["resources"][0]["before"] = serde_json::json!({"kind":"absent"});
        valid_absent_conversion["resources"][0]["authority"]["entry"] = serde_json::Value::Null;
        let result = serde_json::from_value::<OperationPlan>(valid_absent_conversion.clone());
        cases.push(serde_json::json!({
            "operation": "optiscaler",
            "before": valid_absent_conversion["resources"][0]["before"],
            "entry": valid_absent_conversion["resources"][0]["authority"]["entry"],
            "owned_wine_rule_before": valid_absent_conversion["resources"][1]["before"],
            "accepted": result.is_ok()
        }));
        assert!(result.is_ok());
        println!("S6_CASES_JSON={}", serde_json::to_string(&cases).unwrap());
    }

    #[test]
    fn local_records_preserve_snapshots_raw_links_and_both_resource_policies() {
        // Given O, A, B and raw non-UTF-8 internal symlink representation.
        let mut plan = plan(OperationKind::Optiscaler);
        if let TransactionResource::GameEntry { original, .. } = &mut plan.resources[0] {
            *original = EntrySnapshot::Symlink {
                raw_link_text: vec![b'b', b'/', 0xff],
                referent_object: digest(b"O"),
                referent_identity: identity(),
                mode: 0o777,
            };
        }
        let record = OperationRecord {
            schema_version: SchemaVersion,
            operation_id: digest(b"operation"),
            plan,
            original_generation: digest(b"O"),
            before_snapshot: digest(b"A"),
            state: JournalState::Prepared,
            restore_target: None,
            publications: Vec::new(),
            introduced_directories: Vec::new(),
        };
        // When private journal and manifest are persisted and reloaded.
        let manifest = InstallationManifest {
            schema_version: SchemaVersion,
            installation: installation(),
            originals: vec![OriginalGeneration {
                snapshot_id: digest(b"O"),
                build_id: Some(40),
                resources: record.plan.resources.clone(),
            }],
            operations: vec![record.operation_id.clone()],
        };
        // Then private bytes and independent original/before/after state roundtrip losslessly.
        assert_roundtrip(&record);
        assert_roundtrip(&manifest);
        for state in [
            JournalState::Preparing,
            JournalState::Prepared,
            JournalState::Applying,
            JournalState::Active,
            JournalState::Restoring,
            JournalState::Restored,
            JournalState::RecoveryNeeded,
            JournalState::Conflict,
        ] {
            assert_roundtrip(&state);
        }
        assert_ne!(record.original_generation, record.before_snapshot);
        let private = serde_json::to_value(&record).unwrap();
        assert_eq!(
            private["plan"]["resources"][0]["original"]["raw_link_text"],
            serde_json::json!([98, 47, 255])
        );
        assert!(private["plan"]["resources"][1].get("original").is_none());
    }

    #[test]
    fn candidate_identity_distinguishes_lossy_paths_and_scan_component_scope() {
        // Given distinct raw names with equal lossy display strings.
        let first = RelativePathBytes::try_from(vec![b'b', b'/', 0xff]).unwrap();
        let second = RelativePathBytes::try_from(vec![b'b', b'/', 0xfe]).unwrap();
        assert_eq!(
            String::from_utf8_lossy(first.as_bytes()),
            String::from_utf8_lossy(second.as_bytes())
        );
        // When IDs are bound to raw bytes, scan and component.
        let id = CandidateId::for_path(
            &digest(b"scan"),
            first.as_bytes(),
            ComponentKind::DlssSuperResolution,
        );
        // Then collisions in display strings cannot authorize another resource.
        assert_ne!(
            id,
            CandidateId::for_path(
                &digest(b"scan"),
                second.as_bytes(),
                ComponentKind::DlssSuperResolution
            )
        );
        assert_ne!(
            id,
            CandidateId::for_path(
                &digest(b"other-scan"),
                first.as_bytes(),
                ComponentKind::DlssSuperResolution
            )
        );
        assert_ne!(
            id,
            CandidateId::for_path(
                &digest(b"scan"),
                first.as_bytes(),
                ComponentKind::DlssFrameGeneration
            )
        );
        assert_roundtrip(&first);
        for raw in [
            b"/abs".as_slice(),
            b"../dll",
            b"a/../dll",
            b"a\\dll",
            b"C:dll",
            b"a//dll",
            b"a\0dll",
        ] {
            assert!(RelativePathBytes::try_from(raw.to_vec()).is_err());
        }
    }

    #[test]
    fn stale_identity_build_environment_and_package_bindings_are_rejected() {
        // Given a stored plan and separately refreshed authority.
        let plan = plan(OperationKind::NativeUpdate);
        let mut mutations = Vec::new();
        let mut fresh = plan.authority.clone();
        fresh.installation.filesystem.inode += 1;
        mutations.push(fresh);
        let mut fresh = plan.authority.clone();
        fresh.installation.resolved_root =
            AbsolutePathBytes::try_from(b"/fixture/relocated".to_vec()).unwrap();
        mutations.push(fresh);
        let mut fresh = plan.authority.clone();
        fresh.build_id = Some(41);
        mutations.push(fresh);
        let mut fresh = plan.authority.clone();
        fresh.environment.manifest_sha256 = digest(b"new-manifest");
        mutations.push(fresh);
        let mut fresh = plan.authority.clone();
        fresh.package_hashes = vec![digest(b"other-package")];
        mutations.push(fresh);
        let mut fresh = plan.authority.clone();
        fresh.selected_candidates.clear();
        mutations.push(fresh);
        // When fresh identity/binding differs, even with the same app ID.
        for fresh in mutations {
            // Then a stale plan is a conflict and no write is authorized.
            let error = plan.check_fresh_binding(&fresh).unwrap_err();
            assert!(matches!(error, UpscalingError::StalePlan));
            assert_eq!(error.exit_code(), 3);
        }
        assert!(plan.check_fresh_binding(&plan.authority).is_ok());
    }

    #[test]
    fn storage_resolution_and_typed_exit_codes_follow_exact_contract() {
        // Given explicitly resolved XDG roots and installation identity.
        let identity = installation();
        // When durable/cache locations are computed.
        let layout = StorageLayout::resolve(
            Some(Path::new("/fixture/data")),
            Some(Path::new("/fixture/cache")),
        )
        .unwrap();
        // Then objects, manifests, journals and lock stay in the declared stores.
        assert_eq!(
            layout.object(&digest(b"O")),
            Path::new("/fixture/data/protonbuddy/upscaling/objects").join(digest(b"O").as_str())
        );
        assert_eq!(
            layout.manifest(&identity),
            layout.installation(&identity).join("manifest.json")
        );
        assert_eq!(
            layout.lock(&identity),
            layout.installation(&identity).join("lock")
        );
        assert_eq!(
            layout.journal(&identity, &digest(b"operation")),
            layout
                .installation(&identity)
                .join("operations")
                .join(format!("{}.json", digest(b"operation").as_str()))
        );
        assert_eq!(
            layout.downloads(),
            Path::new("/fixture/cache/protonbuddy/upscaling/downloads")
        );
        assert!(StorageLayout::resolve(None, Some(Path::new("/fixture/cache"))).is_err());
        assert!(
            StorageLayout::resolve(Some(Path::new(".")), Some(Path::new("/fixture/cache")))
                .is_err()
        );
        assert_eq!(UpscalingError::InvalidInput.exit_code(), 2);
        assert_eq!(UpscalingError::Conflict.exit_code(), 3);
        assert_eq!(UpscalingError::RecoveryNeeded.exit_code(), 4);
        assert_eq!(
            UpscalingError::from(std::io::Error::other("private path")).exit_code(),
            4
        );
        let mut relocated = identity.clone();
        relocated.filesystem.inode += 1;
        assert_ne!(identity.id(), relocated.id());
    }
}
