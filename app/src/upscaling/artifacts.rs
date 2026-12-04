//! Explicit acquisition writes only a caller-supplied private cache, not a deployment.
//! Catalog integrity, local provenance and runtime compatibility are separate facts.

use crate::upscaling::inspect::inspect_bytes;
use crate::upscaling::types::{
    ComponentKind, GraphicsApi, InspectionEvidence, MAX_7Z_DECODER_MEMORY_BYTES,
    MAX_ARCHIVE_ENTRIES, MAX_DECLARED_EXPANSION_BYTES, MAX_DLL_BYTES, MAX_MATERIALIZED_BYTES,
    MAX_PACKAGE_BYTES, SchemaVersion, Sha256Digest, UpscalingError,
};
use rustix::fs::{Mode, OFlags, RenameFlags, mkdirat, openat, renameat_with};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

const MAX_HEADER_BYTES: u64 = 64 * 1024;
#[cfg(feature = "upscaler-downloads")]
const MAX_REDIRECTS: usize = 5;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RemoteArtifact {
    pub url: String,
    pub size: u64,
    pub sha256: Sha256Digest,
    pub digest_provenance: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackageFormat {
    Dll,
    Zip,
    SevenZip,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogMember {
    pub path: String,
    pub destination: String,
    pub size: u64,
    pub sha256: Sha256Digest,
    pub role: String,
    pub component: Option<ComponentKind>,
    pub api: Option<GraphicsApi>,
    pub machine: Option<u16>,
    pub file_version: Option<String>,
    pub production: bool,
    pub materialize: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LicenseNotice {
    pub path: String,
    pub description: String,
    pub supplemental: Option<RemoteArtifact>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogPackage {
    pub id: String,
    pub release: String,
    pub revision: String,
    pub source: RemoteArtifact,
    pub format: PackageFormat,
    pub members: Vec<CatalogMember>,
    pub licenses: Vec<LicenseNotice>,
    pub companions: BTreeMap<String, Vec<String>>,
    pub archive_entry_count: Option<usize>,
    pub archive_declared_bytes: Option<u64>,
    pub selection_conflict: Option<String>,
    /// Actual release-member observations, not instructions or source-master defaults.
    pub configuration: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Catalog {
    pub schema_version: SchemaVersion,
    pub checked_date: String,
    pub packages: Vec<CatalogPackage>,
}

/// Load only the shipped immutable catalog.
///
/// # Errors
/// Refuses invalid schema, URLs, destinations, bounds or revision metadata.
pub fn catalog() -> Result<Catalog, UpscalingError> {
    let catalog: Catalog = serde_json::from_str(include_str!("../../data/upscaling/catalog.json"))
        .map_err(|_| UpscalingError::InvalidInput)?;
    let mut ids = HashSet::new();
    for package in &catalog.packages {
        if !ids.insert(&package.id)
            || package.revision.len() != 40
            || !package.revision.bytes().all(|b| b.is_ascii_hexdigit())
            || package.source.size > MAX_PACKAGE_BYTES
            || package.members.is_empty()
        {
            return Err(UpscalingError::Integrity);
        }
        remote_url(&package.source.url, false)?;
        if package
            .source
            .url
            .starts_with("https://raw.githubusercontent.com/")
            && !package.source.url.contains(&package.revision)
            || package.source.url.starts_with("https://github.com/")
                && !package
                    .source
                    .url
                    .contains(&format!("/releases/download/{}/", package.release))
        {
            return Err(UpscalingError::Integrity);
        }
        let mut paths = HashSet::new();
        for member in &package.members {
            if !paths.insert(normalized_member(&member.path)?.to_lowercase())
                || member.size > member_limit(&member.path)
            {
                return Err(UpscalingError::Integrity);
            }
            normalized_member(&member.destination)?;
        }
        for notice in &package.licenses {
            normalized_member(&notice.path)?;
            if let Some(source) = &notice.supplemental {
                remote_url(&source.url, false)?;
                if !source.url.contains(&package.revision) || source.size > MAX_HEADER_BYTES * 2 {
                    return Err(UpscalingError::Integrity);
                }
            }
        }
    }
    Ok(catalog)
}

fn selected_package(id: &str) -> Result<CatalogPackage, UpscalingError> {
    catalog()?
        .packages
        .into_iter()
        .find(|package| package.id == id)
        .ok_or(UpscalingError::InvalidInput)
}

/// Normalize both archive separator forms without lossy decoding or path repair.
///
/// # Errors
/// Refuses absolute, drive, UNC, parent, NUL, empty or ambiguous Windows names.
pub fn normalized_member(name: &str) -> Result<String, UpscalingError> {
    let normalized = name.replace('\\', "/");
    let normalized = normalized.strip_suffix('/').unwrap_or(&normalized);
    if normalized.is_empty()
        || normalized.len() > 4096
        || normalized.starts_with('/')
        || normalized.chars().any(|c| c == '\0' || c.is_control())
        || normalized.split('/').any(|part| {
            part.is_empty()
                || part == "."
                || part == ".."
                || part.contains(':')
                || part.ends_with(['.', ' '])
        })
    {
        return Err(UpscalingError::UnsafePath);
    }
    Ok(normalized.to_owned())
}

fn member_limit(name: &str) -> u64 {
    if name.to_ascii_lowercase().ends_with(".dll") {
        MAX_DLL_BYTES
    } else {
        MAX_MATERIALIZED_BYTES
    }
}

fn local_payload(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    [".dll", ".ini", ".txt", ".md", ".bin", ".json", ".dat"]
        .iter()
        .any(|extension| name.ends_with(extension))
        || name
            .rsplit('/')
            .next()
            .is_some_and(|n| n.starts_with("license"))
}

fn io_error(error: rustix::io::Errno) -> UpscalingError {
    UpscalingError::Io(error.into())
}

// Open every ancestor relative to the previous descriptor; O_NONBLOCK avoids FIFO hangs.
fn anchored(path: &Path, directory: bool) -> Result<File, UpscalingError> {
    let mut current = File::from(
        openat(
            rustix::fs::CWD,
            if path.is_absolute() { "/" } else { "." },
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(io_error)?,
    );
    let parts: Vec<_> = path.components().collect();
    for (index, part) in parts.iter().enumerate() {
        let name = match part {
            Component::RootDir | Component::CurDir => continue,
            Component::Normal(name) => name,
            Component::ParentDir | Component::Prefix(_) => return Err(UpscalingError::UnsafePath),
        };
        let flags = OFlags::RDONLY
            | OFlags::NOFOLLOW
            | OFlags::NONBLOCK
            | if directory || index + 1 != parts.len() {
                OFlags::DIRECTORY
            } else {
                OFlags::empty()
            };
        current = File::from(
            openat(&current, *name, flags, Mode::empty())
                .map_err(|_| UpscalingError::UnsafePath)?,
        );
    }
    let metadata = current.metadata()?;
    if directory && !metadata.is_dir()
        || !directory && (!metadata.is_file() || metadata.nlink() != 1)
    {
        return Err(UpscalingError::UnsafePath);
    }
    Ok(current)
}

fn child_directory(parent: &File, name: &str, create: bool) -> Result<File, UpscalingError> {
    if create {
        match mkdirat(parent, name, Mode::from_raw_mode(0o700)) {
            Ok(()) | Err(rustix::io::Errno::EXIST) => {}
            Err(error) => return Err(io_error(error)),
        }
    }
    let directory = File::from(
        openat(
            parent,
            name,
            OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(|_| UpscalingError::UnsafePath)?,
    );
    if directory.metadata()?.mode() & 0o077 != 0 {
        return Err(UpscalingError::UnsafePath);
    }
    Ok(directory)
}

fn payload_file(root: &File, name: &str, create: bool) -> Result<File, UpscalingError> {
    let name = normalized_member(name)?;
    let mut parent = root.try_clone()?;
    let parts: Vec<_> = name.split('/').collect();
    for part in &parts[..parts.len() - 1] {
        parent = child_directory(&parent, part, create)?;
    }
    let flags = OFlags::NOFOLLOW
        | OFlags::NONBLOCK
        | if create {
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL
        } else {
            OFlags::RDONLY
        };
    let file = File::from(
        openat(
            &parent,
            parts[parts.len() - 1],
            flags,
            Mode::from_raw_mode(0o600),
        )
        .map_err(io_error)?,
    );
    let meta = file.metadata()?;
    if !meta.is_file() || meta.nlink() != 1 || meta.mode() & 0o077 != 0 {
        return Err(UpscalingError::UnsafePath);
    }
    if create {
        parent.sync_all()?;
    }
    Ok(file)
}

fn hash_reader(reader: &mut dyn Read, limit: u64) -> Result<(u64, Sha256Digest), UpscalingError> {
    let mut hash = Sha256::new();
    let mut count = 0_u64;
    let mut buffer = [0; 64 * 1024];
    loop {
        let size = reader.read(&mut buffer)?;
        if size == 0 {
            break;
        }
        count = count
            .checked_add(u64::try_from(size).map_err(|_| UpscalingError::Integrity)?)
            .ok_or(UpscalingError::Integrity)?;
        if count > limit {
            return Err(UpscalingError::Integrity);
        }
        hash.update(&buffer[..size]);
    }
    Ok((
        count,
        Sha256Digest::try_from(format!("{:x}", hash.finalize()))?,
    ))
}

fn bounded_bytes(reader: &mut dyn Read, size: u64, limit: u64) -> Result<Vec<u8>, UpscalingError> {
    if size > limit {
        return Err(UpscalingError::Integrity);
    }
    let mut bytes = Vec::new();
    reader.take(size + 1).read_to_end(&mut bytes)?;
    if u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)? != size {
        return Err(UpscalingError::Integrity);
    }
    Ok(bytes)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AcquiredMember {
    pub source_path: String,
    pub destination: String,
    pub sha256: Sha256Digest,
    pub size: u64,
    pub component: Option<ComponentKind>,
    pub api: Option<GraphicsApi>,
    pub machine: Option<u16>,
    pub file_version: Option<String>,
    pub role: String,
    pub production: bool,
    pub materialized: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageAudit {
    pub schema_version: SchemaVersion,
    pub package_id: Option<String>,
    pub provenance: String,
    pub container_sha256: Option<Sha256Digest>,
    pub entry_count: usize,
    pub declared_bytes: u64,
    pub members: Vec<AcquiredMember>,
    pub conflicts: Vec<String>,
    pub missing_notices: Vec<String>,
}

#[derive(Debug)]
pub struct ValidatedPackage {
    path: PathBuf,
    audit: PackageAudit,
}

impl ValidatedPackage {
    pub fn audit(&self) -> &PackageAudit {
        &self.audit
    }
    pub fn cache_path(&self) -> &Path {
        &self.path
    }

    /// Read verified cached bytes, rechecking stale cache content on every use.
    ///
    /// # Errors
    /// Refuses missing, changed, linked, nonprivate or unmaterialized payloads.
    pub fn read_member(&self, destination: &str) -> Result<Vec<u8>, UpscalingError> {
        let member = self
            .audit
            .members
            .iter()
            .find(|m| m.materialized && m.destination == destination)
            .ok_or(UpscalingError::InvalidInput)?;
        let root = cache_root(&self.path)?;
        let bytes = bounded_bytes(
            &mut payload_file(&root, destination, false)?,
            member.size,
            member_limit(destination),
        )?;
        if Sha256Digest::of_bytes(&bytes) != member.sha256 {
            return Err(UpscalingError::Integrity);
        }
        Ok(bytes)
    }
}

fn role(
    bytes: &[u8],
    known: Option<&CatalogMember>,
) -> Result<(Option<ComponentKind>, String, bool, Option<GraphicsApi>), UpscalingError> {
    let inspection = inspect_bytes(bytes);
    if !matches!(inspection.machine, Some(0x8664 | 0x14c)) {
        return Err(UpscalingError::Integrity);
    }
    let pe = pelite::PeFile::from_bytes(bytes).map_err(|_| UpscalingError::Integrity)?;
    let format_matches_machine = match &pe {
        pelite::Wrap::T32(_) => inspection.machine == Some(0x14c),
        pelite::Wrap::T64(_) => inspection.machine == Some(0x8664),
    };
    if !format_matches_machine {
        return Err(UpscalingError::Integrity);
    }
    if pe.file_header().Characteristics & 0x2000 == 0 {
        return Err(UpscalingError::Integrity);
    }
    if let Some(known) = known {
        if inspection.machine != known.machine {
            return Err(UpscalingError::Integrity);
        }
        return Ok((
            known.component,
            known.role.clone(),
            known.production,
            known.api,
        ));
    }
    if !inspection.complete {
        return Err(UpscalingError::Integrity);
    }
    let exports = inspection
        .evidence
        .iter()
        .find_map(|e| match e {
            InspectionEvidence::PeExports(names) => Some(names.as_slice()),
            _ => None,
        })
        .unwrap_or(&[]);
    let has = |name: &str| exports.iter().any(|e| e == name);
    let info = pe.resources().ok().and_then(|r| r.version_info().ok());
    let value = |key: &str| {
        info.as_ref()
            .and_then(|i| i.translation().iter().find_map(|l| i.value(*l, key)))
            .unwrap_or_default()
    };
    let original = value("OriginalFilename").to_ascii_lowercase();
    let product = value("ProductName").to_ascii_lowercase();
    let description = value("FileDescription").to_ascii_lowercase();
    if description.contains("debug")
        || description.contains("development")
        || info
            .as_ref()
            .and_then(|i| i.fixed())
            .is_some_and(|fixed| fixed.dwFileFlags & 1 != 0)
    {
        return Err(UpscalingError::InvalidComponent);
    }
    let ngx = has("NVSDK_NGX_GetAPIVersion") && has("NVSDK_NGX_D3D12_EvaluateFeature");
    let production = description.contains("production") && !description.contains("dev");
    let component = if ngx && production {
        let product_role = match product.as_str() {
            "nvidia deep learning supersampling" => Some(ComponentKind::DlssSuperResolution),
            name if name.starts_with("nvidia dlss-g") => Some(ComponentKind::DlssFrameGeneration),
            "nvidia dlss ray reconstruction" => Some(ComponentKind::DlssRayReconstruction),
            _ => None,
        };
        let original_role = match original.as_str() {
            "nvngx_dlss.dll" => Some(ComponentKind::DlssSuperResolution),
            "nvngx_dlssg.dll" => Some(ComponentKind::DlssFrameGeneration),
            "nvngx_dlssd.dll" => Some(ComponentKind::DlssRayReconstruction),
            _ => None,
        };
        if product_role.is_some() && original_role.is_some() && product_role != original_role {
            return Err(UpscalingError::InvalidComponent);
        }
        product_role.or(original_role)
    } else if [
        "ffxConfigure",
        "ffxCreateContext",
        "ffxDestroyContext",
        "ffxDispatch",
        "ffxQuery",
    ]
    .iter()
    .all(|n| has(n))
    {
        if description.contains("loader library") {
            Some(ComponentKind::FsrLoader)
        } else if description.contains("upscaler library") {
            Some(ComponentKind::FsrUpscalerProvider)
        } else if description.contains("frame generation library") {
            Some(ComponentKind::FsrFrameGenerationProvider)
        } else if product == "amd fidelityfx"
            && (description == "dx12 amd fidelityfx library"
                || description == "vk amd fidelityfx library")
        {
            Some(ComponentKind::FsrMonolithicApi)
        } else {
            None
        }
    } else {
        None
    };
    let component = component.ok_or(UpscalingError::InvalidComponent)?;
    let api = match component {
        ComponentKind::FsrMonolithicApi => Some(if description.starts_with("vk ") {
            GraphicsApi::Vulkan
        } else {
            GraphicsApi::Dx12
        }),
        ComponentKind::FsrLoader
        | ComponentKind::FsrUpscalerProvider
        | ComponentKind::FsrFrameGenerationProvider => Some(GraphicsApi::Dx12),
        ComponentKind::DlssSuperResolution
        | ComponentKind::DlssFrameGeneration
        | ComponentKind::DlssRayReconstruction
        | ComponentKind::FsrLegacyCandidate
        | ComponentKind::FsrSharedCandidate
        | ComponentKind::OtherAmdEffect => None,
    };
    Ok((
        Some(component),
        format!("{component:?}"),
        production || product == "amd fidelityfx" || product.starts_with("amd fidelityfx "),
        api,
    ))
}

fn reject_renamed_component(
    name: &str,
    component: Option<ComponentKind>,
) -> Result<(), UpscalingError> {
    let expected = match name
        .rsplit('/')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "nvngx_dlss.dll" => Some(ComponentKind::DlssSuperResolution),
        "nvngx_dlssg.dll" => Some(ComponentKind::DlssFrameGeneration),
        "nvngx_dlssd.dll" => Some(ComponentKind::DlssRayReconstruction),
        _ => None,
    };
    if expected.is_some() && expected != component {
        return Err(UpscalingError::InvalidComponent);
    }
    Ok(())
}

struct Parser<'a, F> {
    expected: Option<&'a CatalogPackage>,
    known: &'a Catalog,
    audit: PackageAudit,
    names: HashSet<String>,
    destinations: BTreeMap<String, Sha256Digest>,
    materialized: u64,
    sink: F,
}

impl<F: FnMut(&AcquiredMember, &[u8]) -> Result<(), UpscalingError>> Parser<'_, F> {
    fn entry(&mut self, name: &str, size: u64, directory: bool) -> Result<String, UpscalingError> {
        let name = normalized_member(name)?;
        self.audit.entry_count += 1;
        self.audit.declared_bytes = self
            .audit
            .declared_bytes
            .checked_add(size)
            .ok_or(UpscalingError::Integrity)?;
        if self.audit.entry_count > MAX_ARCHIVE_ENTRIES
            || self.audit.declared_bytes > MAX_DECLARED_EXPANSION_BYTES
            || !self.names.insert(name.to_lowercase())
            || !directory && size > member_limit(&name)
        {
            return Err(UpscalingError::Integrity);
        }
        Ok(name)
    }

    fn file(&mut self, name: &str, size: u64, reader: &mut dyn Read) -> Result<(), UpscalingError> {
        let expected = self
            .expected
            .and_then(|p| p.members.iter().find(|m| m.path == name));
        if self.expected.is_some() && expected.is_none()
            || self.expected.is_none() && !local_payload(name)
        {
            return Ok(());
        }
        let bytes = bounded_bytes(reader, size, member_limit(name))?;
        let digest = Sha256Digest::of_bytes(&bytes);
        if let Some(expected) = expected
            && (expected.size != size || expected.sha256 != digest)
        {
            return Err(UpscalingError::Integrity);
        }
        let known = expected.or_else(|| {
            self.known
                .packages
                .iter()
                .flat_map(|p| &p.members)
                .find(|m| m.sha256 == digest)
        });
        let is_dll = name.to_ascii_lowercase().ends_with(".dll");
        let (component, role_name, production, api) = if is_dll {
            role(&bytes, known)?
        } else {
            (
                None,
                known
                    .map(|m| m.role.clone())
                    .unwrap_or_else(|| "local_data".to_owned()),
                false,
                None,
            )
        };
        reject_renamed_component(name, component)?;
        let inspection = is_dll.then(|| inspect_bytes(&bytes));
        let materialized = expected.is_none_or(|m| m.materialize);
        let destination = expected
            .map(|m| m.destination.clone())
            .unwrap_or_else(|| name.to_owned());
        let member = AcquiredMember {
            source_path: name.to_owned(),
            destination: destination.clone(),
            sha256: digest.clone(),
            size,
            component,
            api,
            machine: inspection.as_ref().and_then(|p| p.machine),
            file_version: inspection.and_then(|p| p.file_version),
            role: role_name,
            production,
            materialized,
        };
        if materialized {
            let key = destination.to_lowercase();
            if let Some(previous) = self.destinations.get(&key) {
                if previous != &digest {
                    self.audit.conflicts.push(destination);
                }
            } else {
                self.materialized = self
                    .materialized
                    .checked_add(size)
                    .ok_or(UpscalingError::Integrity)?;
                if self.materialized > MAX_MATERIALIZED_BYTES {
                    return Err(UpscalingError::Integrity);
                }
                (self.sink)(&member, &bytes)?;
                self.destinations.insert(key, digest);
            }
        }
        self.audit.members.push(member);
        Ok(())
    }
}

fn zip_entries<F: FnMut(&AcquiredMember, &[u8]) -> Result<(), UpscalingError>>(
    source: &mut File,
    parser: &mut Parser<'_, F>,
) -> Result<(), UpscalingError> {
    zip_directory_bound(source)?;
    let mut archive = zip::ZipArchive::new(source).map_err(|_| UpscalingError::Integrity)?;
    if archive.len() > MAX_ARCHIVE_ENTRIES {
        return Err(UpscalingError::Integrity);
    }
    for index in 0..archive.len() {
        let raw = archive
            .by_index_raw(index)
            .map_err(|_| UpscalingError::Integrity)?;
        let name = std::str::from_utf8(raw.name_raw()).map_err(|_| UpscalingError::UnsafePath)?;
        // zip's lossy decoded name must not replace invalid or alternate path encodings.
        if raw.name().map_err(|_| UpscalingError::UnsafePath)?.as_ref() != name
            || raw.encrypted()
            || !matches!(
                raw.compression(),
                zip::CompressionMethod::Stored | zip::CompressionMethod::Deflated
            )
        {
            return Err(UpscalingError::Integrity);
        }
        let directory = raw.is_dir();
        if raw.external_attributes() & 0x400 != 0 {
            return Err(UpscalingError::UnsafePath);
        }
        let mode = raw.unix_mode().unwrap_or(0) & 0o170000;
        if !matches!(mode, 0 | 0o100000 | 0o040000)
            || directory && mode == 0o100000
            || !directory && mode == 0o040000
        {
            return Err(UpscalingError::UnsafePath);
        }
        let size = raw.size();
        let name = parser.entry(name, size, directory)?;
        drop(raw);
        if !directory {
            let mut file = archive
                .by_index(index)
                .map_err(|_| UpscalingError::Integrity)?;
            parser.file(&name, size, &mut file)?;
        }
    }
    Ok(())
}

// Reject excessive central-directory counts before zip allocates its index.
fn zip_directory_bound(source: &mut File) -> Result<(), UpscalingError> {
    let length = source.metadata()?.len();
    let tail_size = length.min(65_557);
    source.seek(SeekFrom::Start(length - tail_size))?;
    let tail = bounded_bytes(&mut (&mut *source).take(tail_size), tail_size, 65_557)?;
    let position = (0..tail.len().saturating_sub(21))
        .rev()
        .find(|&position| {
            tail.get(position..position + 4) == Some(b"PK\x05\x06")
                && position
                    + 22
                    + usize::from(u16::from_le_bytes([
                        tail[position + 20],
                        tail[position + 21],
                    ]))
                    == tail.len()
        })
        .ok_or(UpscalingError::Integrity)?;
    let eocd = &tail[position..position + 22];
    let count = u16::from_le_bytes([eocd[10], eocd[11]]);
    if eocd[4..8] != [0; 4]
        || eocd[8..10] != eocd[10..12]
        || count == u16::MAX
        || usize::from(count) > MAX_ARCHIVE_ENTRIES
    {
        return Err(UpscalingError::Integrity);
    }
    let size = u64::from(u32::from_le_bytes(
        eocd[12..16]
            .try_into()
            .map_err(|_| UpscalingError::Integrity)?,
    ));
    let offset = u64::from(u32::from_le_bytes(
        eocd[16..20]
            .try_into()
            .map_err(|_| UpscalingError::Integrity)?,
    ));
    let end = offset.checked_add(size).ok_or(UpscalingError::Integrity)?;
    if end > length - tail_size + u64::try_from(position).map_err(|_| UpscalingError::Integrity)? {
        return Err(UpscalingError::Integrity);
    }
    source.seek(SeekFrom::Start(offset))?;
    let mut actual = 0_usize;
    while source.stream_position()? < end {
        let mut entry = [0; 46];
        source
            .read_exact(&mut entry)
            .map_err(|_| UpscalingError::Integrity)?;
        actual += 1;
        let name = u16::from_le_bytes([entry[28], entry[29]]);
        let extra = u16::from_le_bytes([entry[30], entry[31]]);
        let comment = u16::from_le_bytes([entry[32], entry[33]]);
        if entry[..4] != *b"PK\x01\x02" || actual > MAX_ARCHIVE_ENTRIES || name == 0 || name > 4096
        {
            return Err(UpscalingError::Integrity);
        }
        source.seek(SeekFrom::Current(
            i64::from(name) + i64::from(extra) + i64::from(comment),
        ))?;
    }
    if source.stream_position()? != end || actual != usize::from(count) {
        return Err(UpscalingError::Integrity);
    }
    source.seek(SeekFrom::Start(0))?;
    Ok(())
}

/// Count/dictionary guard runs before sevenz-rust2 can decode its encoded header.
fn sevenzip_header(source: &mut File) -> Result<(), UpscalingError> {
    let length = source.metadata()?.len();
    let mut signature = [0; 32];
    source.read_exact(&mut signature)?;
    if signature[..6] != *b"7z\xbc\xaf\x27\x1c"
        || signature[6] != 0
        || u32::from_le_bytes(
            signature[8..12]
                .try_into()
                .map_err(|_| UpscalingError::Integrity)?,
        ) != crc32(&signature[12..32])
    {
        return Err(UpscalingError::Integrity);
    }
    let offset = u64::from_le_bytes(
        signature[12..20]
            .try_into()
            .map_err(|_| UpscalingError::Integrity)?,
    );
    let size = u64::from_le_bytes(
        signature[20..28]
            .try_into()
            .map_err(|_| UpscalingError::Integrity)?,
    );
    let start = 32_u64
        .checked_add(offset)
        .ok_or(UpscalingError::Integrity)?;
    if size == 0
        || size > MAX_HEADER_BYTES
        || start.checked_add(size).is_none_or(|end| end > length)
    {
        return Err(UpscalingError::Integrity);
    }
    source.seek(SeekFrom::Start(start))?;
    let header = bounded_bytes(&mut (&mut *source).take(size), size, MAX_HEADER_BYTES)?;
    if u32::from_le_bytes(
        signature[28..32]
            .try_into()
            .map_err(|_| UpscalingError::Integrity)?,
    ) != crc32(&header)
    {
        return Err(UpscalingError::Integrity);
    }
    let mut reader = HeaderReader(&header);
    match reader.byte()? {
        1 => {} // Plain header allocation is bounded by the small header buffer.
        0x17 => {
            // Encoded headers are deliberately restricted to one single-stream coder.
            // Other header codecs/layouts fail closed, rather than decode with unlimited memory.
            reader.tag(6)?;
            reader.number(MAX_PACKAGE_BYTES)?;
            reader.tag(1)?;
            reader.tag(9)?;
            reader.number(MAX_HEADER_BYTES)?;
            if reader.byte()? != 0 {
                return Err(UpscalingError::Integrity);
            }
            reader.tag(7)?;
            reader.tag(11)?;
            reader.tag(1)?;
            reader.tag(0)?;
            reader.tag(1)?;
            let flags = reader.byte()?;
            if flags & 0xd0 != 0 {
                return Err(UpscalingError::Integrity);
            }
            let method = reader.bytes(usize::from(flags & 15))?;
            let props = if flags & 0x20 != 0 {
                let size = reader.number(16)?;
                reader.bytes(usize::try_from(size).map_err(|_| UpscalingError::Integrity)?)?
            } else {
                &[]
            };
            if decoder_memory(method, props)? > 8 * 1024 * 1024 {
                return Err(UpscalingError::Integrity);
            }
            reader.tag(12)?;
            reader.number(MAX_HEADER_BYTES)?;
            // Remaining header CRC/substream metadata is parsed by the bounded library reader.
        }
        _ => return Err(UpscalingError::Integrity),
    }
    source.seek(SeekFrom::Start(0))?;
    Ok(())
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut value = !0_u32;
    for byte in bytes {
        value ^= u32::from(*byte);
        for _ in 0..8 {
            value = value >> 1 ^ (0xedb88320 & 0_u32.wrapping_sub(value & 1));
        }
    }
    !value
}

struct HeaderReader<'a>(&'a [u8]);
impl<'a> HeaderReader<'a> {
    fn byte(&mut self) -> Result<u8, UpscalingError> {
        let (first, rest) = self.0.split_first().ok_or(UpscalingError::Integrity)?;
        self.0 = rest;
        Ok(*first)
    }
    fn tag(&mut self, tag: u8) -> Result<(), UpscalingError> {
        if self.byte()? != tag {
            return Err(UpscalingError::Integrity);
        }
        Ok(())
    }
    fn bytes(&mut self, size: usize) -> Result<&'a [u8], UpscalingError> {
        let result = self.0.get(..size).ok_or(UpscalingError::Integrity)?;
        self.0 = &self.0[size..];
        Ok(result)
    }
    fn number(&mut self, limit: u64) -> Result<u64, UpscalingError> {
        let first = self.byte()?;
        let mut value = 0_u64;
        let mut mask = 0x80_u8;
        for index in 0..8_u32 {
            if first & mask == 0 {
                value |= u64::from(first & (mask - 1)) << (8 * index);
                return if value <= limit {
                    Ok(value)
                } else {
                    Err(UpscalingError::Integrity)
                };
            }
            value |= u64::from(self.byte()?) << (8 * index);
            mask >>= 1;
        }
        if value <= limit {
            Ok(value)
        } else {
            Err(UpscalingError::Integrity)
        }
    }
}

/// Validate every codec/property before constructing any payload decoder.
///
/// # Errors
/// Refuses unsupported/encrypted codecs, invalid properties or oversized dictionaries.
pub fn decoder_memory(method: &[u8], props: &[u8]) -> Result<u64, UpscalingError> {
    let memory = match method {
        [0] if props.is_empty() => 0,
        [0x21] if props.len() == 1 && props[0] <= 40 => {
            let dictionary = if props[0] == 40 {
                u64::from(u32::MAX)
            } else {
                (2_u64 | u64::from(props[0] & 1)) << (u32::from(props[0] / 2) + 11)
            };
            // lzma-rust2's single-threaded accounting: dictionary + 40 KiB + 64 KiB.
            dictionary + 104 * 1024
        }
        [3, 1, 1] if props.len() == 5 && props[0] < 225 => {
            let dictionary = u64::from(u32::from_le_bytes(
                props[1..5]
                    .try_into()
                    .map_err(|_| UpscalingError::Integrity)?,
            ))
            .max(4096);
            let literal = props[0] % 45;
            let lp = u32::from(literal / 9);
            let lc = u32::from(literal % 9);
            ((dictionary + 15) & !15) + 10 * 1024 + (1536_u64 << (lc + lp))
        }
        [3, 3, 1, 0x1b] if props.is_empty() => 1024 * 1024,
        _ => return Err(UpscalingError::Integrity),
    };
    if memory > MAX_7Z_DECODER_MEMORY_BYTES {
        return Err(UpscalingError::Integrity);
    }
    Ok(memory)
}

fn sevenzip_entries<F: FnMut(&AcquiredMember, &[u8]) -> Result<(), UpscalingError>>(
    source: &mut File,
    parser: &mut Parser<'_, F>,
) -> Result<(), UpscalingError> {
    sevenzip_header(source)?;
    let mut archive = sevenz_rust2::ArchiveReader::new(source, sevenz_rust2::Password::empty())
        .map_err(|_| UpscalingError::Integrity)?;
    archive.set_thread_count(1);
    let metadata = archive.archive();
    if metadata.files.len() > MAX_ARCHIVE_ENTRIES {
        return Err(UpscalingError::Integrity);
    }
    for block in &metadata.blocks {
        let mut memory = 0_u64;
        if block.coders.len() > 4 || block.get_unpack_size() > MAX_DECLARED_EXPANSION_BYTES {
            return Err(UpscalingError::Integrity);
        }
        for coder in &block.coders {
            memory = memory
                .checked_add(decoder_memory(
                    coder.encoder_method_id(),
                    coder.properties(),
                )?)
                .ok_or(UpscalingError::Integrity)?;
            if memory > MAX_7Z_DECODER_MEMORY_BYTES {
                return Err(UpscalingError::Integrity);
            }
        }
    }
    for entry in &metadata.files {
        let mode = entry.windows_attributes >> 16 & 0o170000;
        if entry.is_anti_item
            || entry.windows_attributes & 0x400 != 0
            || !matches!(mode, 0 | 0o040000 | 0o100000)
        {
            return Err(UpscalingError::UnsafePath);
        }
        parser.entry(&entry.name, entry.size, entry.is_directory)?;
    }
    let mut failure = None;
    archive
        .for_each_entries(|entry, reader| {
            if !entry.is_directory {
                let name = normalized_member(&entry.name)
                    .map_err(|_| sevenz_rust2::Error::Other("unsafe member".into()))?;
                if let Err(error) = parser.file(&name, entry.size, reader) {
                    failure = Some(error);
                    return Err(sevenz_rust2::Error::Other("payload refused".into()));
                }
            }
            Ok(true)
        })
        .map_err(|_| failure.take().unwrap_or(UpscalingError::Integrity))?;
    Ok(())
}

fn directory_entries<F: FnMut(&AcquiredMember, &[u8]) -> Result<(), UpscalingError>>(
    root: File,
    parser: &mut Parser<'_, F>,
) -> Result<(), UpscalingError> {
    let mut pending = vec![(root, String::new())];
    while let Some((directory, prefix)) = pending.pop() {
        for entry in fs::read_dir(format!("/proc/self/fd/{}", directory.as_raw_fd()))? {
            let entry = entry?;
            let filename = entry.file_name();
            let filename = filename.to_str().ok_or(UpscalingError::UnsafePath)?;
            let name = if prefix.is_empty() {
                filename.to_owned()
            } else {
                format!("{prefix}/{filename}")
            };
            let mut file = File::from(
                openat(
                    &directory,
                    filename,
                    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK,
                    Mode::empty(),
                )
                .map_err(|_| UpscalingError::UnsafePath)?,
            );
            let metadata = file.metadata()?;
            if metadata.is_dir() {
                parser.entry(&name, 0, true)?;
                pending.push((file, name));
            } else if metadata.is_file() && metadata.nlink() == 1 {
                let name = parser.entry(&name, metadata.len(), false)?;
                parser.file(&name, metadata.len(), &mut file)?;
            } else {
                return Err(UpscalingError::UnsafePath);
            }
        }
    }
    Ok(())
}

fn fsr_split_companion_pairs(catalog: &Catalog) -> Vec<(ComponentKind, GraphicsApi)> {
    let mut pairs = Vec::new();
    for package in &catalog.packages {
        for paths in package.companions.values() {
            // Catalog companion names resolve records; role/API edges come from those records.
            let members: Vec<_> = package
                .members
                .iter()
                .filter(|member| {
                    paths.iter().any(|path| {
                        member.path.as_str() == path.as_str()
                            || member.path.rsplit('/').next() == Some(path.as_str())
                    })
                })
                .collect();
            let loader_apis: Vec<_> = members
                .iter()
                .filter(|member| member.component == Some(ComponentKind::FsrLoader))
                .filter_map(|member| member.api)
                .collect();
            for provider in members.iter().filter(|member| {
                matches!(
                    member.component,
                    Some(
                        ComponentKind::FsrUpscalerProvider
                            | ComponentKind::FsrFrameGenerationProvider
                    )
                )
            }) {
                let Some(api) = provider.api else {
                    continue;
                };
                if loader_apis.contains(&api) {
                    let pair = (provider.component.unwrap(), api);
                    if !pairs.contains(&pair) {
                        pairs.push(pair);
                    }
                }
            }
        }
    }
    pairs
}

fn parse<F: FnMut(&AcquiredMember, &[u8]) -> Result<(), UpscalingError>>(
    input: &Path,
    expected: Option<&CatalogPackage>,
    provenance: &str,
    sink: F,
) -> Result<PackageAudit, UpscalingError> {
    if provenance.len() > 4096 {
        return Err(UpscalingError::InvalidInput);
    }
    let known = catalog()?;
    let directory = fs::symlink_metadata(input)?.is_dir();
    let mut source = anchored(input, directory)?;
    if !directory && source.metadata()?.len() > MAX_PACKAGE_BYTES {
        return Err(UpscalingError::Integrity);
    }
    if !directory {
        let mut magic = [0; 2];
        source
            .read_exact(&mut magic)
            .map_err(|_| UpscalingError::Integrity)?;
        if magic == *b"MZ" && source.metadata()?.len() > MAX_DLL_BYTES {
            return Err(UpscalingError::Integrity);
        }
        source.seek(SeekFrom::Start(0))?;
    }
    let container_sha256 = if directory {
        None
    } else {
        let (size, digest) = hash_reader(&mut source, MAX_PACKAGE_BYTES)?;
        if let Some(package) = expected
            && (size != package.source.size || digest != package.source.sha256)
        {
            return Err(UpscalingError::Integrity);
        }
        source.seek(SeekFrom::Start(0))?;
        Some(digest)
    };
    let mut parser = Parser {
        expected,
        known: &known,
        names: HashSet::new(),
        destinations: BTreeMap::new(),
        materialized: 0,
        sink,
        audit: PackageAudit {
            schema_version: SchemaVersion,
            package_id: expected.map(|p| p.id.clone()),
            provenance: provenance.to_owned(),
            container_sha256,
            entry_count: 0,
            declared_bytes: 0,
            members: Vec::new(),
            conflicts: Vec::new(),
            missing_notices: Vec::new(),
        },
    };
    if directory {
        directory_entries(source, &mut parser)?;
    } else {
        let mut magic = [0; 6];
        source
            .read_exact(&mut magic)
            .map_err(|_| UpscalingError::Integrity)?;
        source.seek(SeekFrom::Start(0))?;
        if magic[..2] == *b"MZ" {
            let name = expected
                .and_then(|p| p.members.first())
                .map(|m| m.path.as_str())
                .or_else(|| input.file_name().and_then(|n| n.to_str()))
                .ok_or(UpscalingError::UnsafePath)?;
            let size = source.metadata()?.len();
            let name = parser.entry(name, size, false)?;
            parser.file(&name, size, &mut source)?;
        } else if magic[..2] == *b"PK" {
            zip_entries(&mut source, &mut parser)?;
        } else if magic == *b"7z\xbc\xaf\x27\x1c" {
            sevenzip_entries(&mut source, &mut parser)?;
        } else {
            return Err(UpscalingError::Integrity);
        }
    }
    if let Some(package) = expected {
        if package.members.iter().any(|m| {
            !parser
                .audit
                .members
                .iter()
                .any(|observed| observed.source_path == m.path)
        }) || package
            .archive_entry_count
            .is_some_and(|n| n != parser.audit.entry_count)
            || package
                .archive_declared_bytes
                .is_some_and(|n| n != parser.audit.declared_bytes)
        {
            return Err(UpscalingError::Integrity);
        }
        for notice in &package.licenses {
            if notice.supplemental.is_some() {
                parser.audit.missing_notices.push(notice.path.clone());
            }
        }
    }
    if parser
        .audit
        .members
        .iter()
        .all(|m| m.component.is_none() && m.role != "optiscaler_proxy")
    {
        return Err(UpscalingError::InvalidComponent);
    }
    let has = |kind| {
        parser
            .audit
            .members
            .iter()
            .any(|m| m.component == Some(kind))
    };
    if (has(ComponentKind::FsrUpscalerProvider) || has(ComponentKind::FsrFrameGenerationProvider))
        && !has(ComponentKind::FsrLoader)
    {
        return Err(UpscalingError::InvalidComponent);
    }
    let split_pairs = fsr_split_companion_pairs(&known);
    let has_matching_role = |member: &AcquiredMember, component: ComponentKind| {
        parser.audit.members.iter().any(|candidate| {
            candidate.component == Some(component)
                && candidate.api == member.api
                && candidate.machine == member.machine
        })
    };
    let incomplete_split = parser
        .audit
        .members
        .iter()
        .any(|member| match member.component {
            Some(ComponentKind::FsrLoader) => {
                let providers: Vec<_> = split_pairs
                    .iter()
                    .filter_map(|(provider, api)| {
                        (Some(api) == member.api.as_ref()).then_some(*provider)
                    })
                    .collect();
                !providers.is_empty()
                    && !providers
                        .iter()
                        .any(|provider| has_matching_role(member, *provider))
            }
            Some(
                provider @ (ComponentKind::FsrUpscalerProvider
                | ComponentKind::FsrFrameGenerationProvider),
            ) => {
                split_pairs.iter().any(|(candidate, api)| {
                    *candidate == provider && Some(api) == member.api.as_ref()
                }) && !has_matching_role(member, ComponentKind::FsrLoader)
            }
            _ => false,
        });
    if incomplete_split {
        return Err(UpscalingError::InvalidComponent);
    }
    if expected.is_none()
        && parser
            .audit
            .members
            .iter()
            .any(|m| m.role == "optiscaler_proxy")
    {
        let bundle = known
            .packages
            .iter()
            .find(|p| p.id == "optiscaler-v0.9.4")
            .ok_or(UpscalingError::Integrity)?;
        if bundle
            .members
            .iter()
            .filter(|m| m.materialize)
            .any(|required| {
                !parser
                    .audit
                    .members
                    .iter()
                    .any(|m| m.destination == required.destination && m.sha256 == required.sha256)
            })
            || bundle
                .licenses
                .iter()
                .filter_map(|n| n.supplemental.as_ref().map(|s| (n, s)))
                .any(|(notice, source)| {
                    !parser
                        .audit
                        .members
                        .iter()
                        .any(|m| m.destination == notice.path && m.sha256 == source.sha256)
                })
        {
            return Err(UpscalingError::InvalidComponent);
        }
    }
    Ok(parser.audit)
}

/// Audit exact pinned bytes, including conflicting copies, without publishing anything.
///
/// # Errors
/// Refuses any mismatched container/member, unsafe entry or undecodable package.
pub fn audit_catalog_file(input: &Path, package_id: &str) -> Result<PackageAudit, UpscalingError> {
    let package = selected_package(package_id)?;
    parse(
        input,
        Some(&package),
        "curated upstream bytes; runtime not observed",
        |_, _| Ok(()),
    )
}

fn cache_root(path: &Path) -> Result<File, UpscalingError> {
    let root = anchored(path, true)?;
    if root.metadata()?.mode() & 0o077 != 0 {
        return Err(UpscalingError::UnsafePath);
    }
    Ok(root)
}

fn publish(
    input: &Path,
    expected: Option<&CatalogPackage>,
    cache: &Path,
    provenance: &str,
    supplements: &[(String, Vec<u8>)],
) -> Result<ValidatedPackage, UpscalingError> {
    let root = cache_root(cache)?;
    let anchored_path = PathBuf::from(format!("/proc/self/fd/{}", root.as_raw_fd()));
    let staging = tempfile::Builder::new()
        .prefix(".acquiring-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(&anchored_path)?;
    let staging_name = staging
        .path()
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(UpscalingError::UnsafePath)?;
    let staging_root = child_directory(&root, staging_name, false)?;
    let mut audit = parse(input, expected, provenance, |member, bytes| {
        let mut file = payload_file(&staging_root, &member.destination, true)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        Ok(())
    })?;
    if !audit.conflicts.is_empty() {
        return Err(UpscalingError::Conflict);
    }
    for (name, bytes) in supplements {
        let notice = expected
            .and_then(|p| p.licenses.iter().find(|n| n.path == *name))
            .ok_or(UpscalingError::Integrity)?;
        let source = notice
            .supplemental
            .as_ref()
            .ok_or(UpscalingError::Integrity)?;
        if source.size != u64::try_from(bytes.len()).map_err(|_| UpscalingError::Integrity)?
            || source.sha256 != Sha256Digest::of_bytes(bytes)
        {
            return Err(UpscalingError::Integrity);
        }
        let mut file = payload_file(&staging_root, name, true)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        audit.members.push(AcquiredMember {
            source_path: name.clone(),
            destination: name.clone(),
            sha256: source.sha256.clone(),
            size: source.size,
            component: None,
            api: None,
            machine: None,
            file_version: None,
            role: "supplemental_license".to_owned(),
            production: false,
            materialized: true,
        });
        audit.missing_notices.retain(|n| n != name);
    }
    if expected.is_some() && !audit.missing_notices.is_empty() {
        return Err(UpscalingError::Integrity);
    }
    audit
        .members
        .sort_by(|a, b| a.source_path.cmp(&b.source_path));
    let serialized = serde_json::to_vec(&audit).map_err(|_| UpscalingError::Integrity)?;
    let id = Sha256Digest::of_bytes(&serialized);
    let mut manifest = payload_file(&staging_root, "manifest.json", true)?;
    manifest.write_all(&serialized)?;
    manifest.sync_all()?;
    staging_root.sync_all()?;
    let name = staging
        .path()
        .file_name()
        .ok_or(UpscalingError::UnsafePath)?;
    match renameat_with(&root, name, &root, id.as_str(), RenameFlags::NOREPLACE) {
        Ok(()) => root.sync_all()?,
        Err(rustix::io::Errno::EXIST) => {}
        Err(error) => return Err(io_error(error)),
    }
    let result = ValidatedPackage {
        path: cache.join(id.as_str()),
        audit,
    };
    let published = child_directory(&root, id.as_str(), false)?;
    let existing = bounded_bytes(
        &mut payload_file(&published, "manifest.json", false)?,
        u64::try_from(serialized.len()).map_err(|_| UpscalingError::Integrity)?,
        8 * 1024 * 1024,
    )?;
    if existing != serialized {
        return Err(UpscalingError::Integrity);
    }
    for member in &result.audit.members {
        if member.materialized {
            result.read_member(&member.destination)?;
        }
    }
    Ok(result)
}

/// Import a DLL, ZIP/7z or explicit directory using the same payload boundary as downloads.
///
/// # Errors
/// Refuses unsafe/inconclusive/incomplete input and never publishes a partial package.
pub fn import(
    input: &Path,
    cache: &Path,
    provenance: &str,
) -> Result<ValidatedPackage, UpscalingError> {
    publish(input, None, cache, provenance, &[])
}

/// Publish a catalog container with its separately acquired pinned notice bytes.
///
/// # Errors
/// Refuses wrong/missing notices, conflicting copies and all ordinary import failures.
pub fn import_catalog(
    input: &Path,
    package_id: &str,
    cache: &Path,
    supplements: &[(String, Vec<u8>)],
) -> Result<ValidatedPackage, UpscalingError> {
    let package = selected_package(package_id)?;
    publish(
        input,
        Some(&package),
        cache,
        "curated upstream bytes; runtime not observed",
        supplements,
    )
}

/// Reopen a persisted catalog acquisition without network access.
///
/// The current shipped catalog reconstructs the exact canonical manifest and its
/// content address. Deserialized local audit fields never authorize payloads.
///
/// # Errors
/// Returns `None` only when that address is absent. An existing but damaged,
/// linked or nonprivate manifest/member is an error, never a download fallback.
pub fn open_cached_catalog(
    package_id: &str,
    cache: &Path,
) -> Result<Option<ValidatedPackage>, UpscalingError> {
    open_cached_package(&selected_package(package_id)?, cache)
}

fn open_cached_package(
    package: &CatalogPackage,
    cache: &Path,
) -> Result<Option<ValidatedPackage>, UpscalingError> {
    if package.selection_conflict.is_some() {
        return Err(UpscalingError::Conflict);
    }
    let (entry_count, declared_bytes) = match package.format {
        PackageFormat::Dll => (1, package.source.size),
        PackageFormat::Zip | PackageFormat::SevenZip => (
            package
                .archive_entry_count
                .ok_or(UpscalingError::Integrity)?,
            package
                .archive_declared_bytes
                .ok_or(UpscalingError::Integrity)?,
        ),
    };
    let mut members = package
        .members
        .iter()
        .map(|member| AcquiredMember {
            source_path: member.path.clone(),
            destination: member.destination.clone(),
            sha256: member.sha256.clone(),
            size: member.size,
            component: member.component,
            api: member.api,
            machine: member.machine,
            file_version: member.file_version.clone(),
            role: member.role.clone(),
            production: member.production,
            materialized: member.materialize,
        })
        .collect::<Vec<_>>();
    for notice in &package.licenses {
        if let Some(source) = &notice.supplemental {
            members.push(AcquiredMember {
                source_path: notice.path.clone(),
                destination: notice.path.clone(),
                sha256: source.sha256.clone(),
                size: source.size,
                component: None,
                api: None,
                machine: None,
                file_version: None,
                role: "supplemental_license".to_owned(),
                production: false,
                materialized: true,
            });
        }
    }
    members.sort_by(|a, b| a.source_path.cmp(&b.source_path));
    let audit = PackageAudit {
        schema_version: SchemaVersion,
        package_id: Some(package.id.clone()),
        provenance: "curated upstream bytes; runtime not observed".to_owned(),
        container_sha256: Some(package.source.sha256.clone()),
        entry_count,
        declared_bytes,
        members,
        conflicts: Vec::new(),
        missing_notices: Vec::new(),
    };
    let serialized = serde_json::to_vec(&audit).map_err(|_| UpscalingError::Integrity)?;
    let id = Sha256Digest::of_bytes(&serialized);
    let root = cache_root(cache)?;
    let directory = match openat(
        &root,
        id.as_str(),
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW,
        Mode::empty(),
    ) {
        Ok(fd) => File::from(fd),
        Err(rustix::io::Errno::NOENT) => return Ok(None),
        Err(error) => return Err(io_error(error)),
    };
    if directory.metadata()?.mode() & 0o077 != 0 {
        return Err(UpscalingError::UnsafePath);
    }
    let existing = bounded_bytes(
        &mut payload_file(&directory, "manifest.json", false)?,
        u64::try_from(serialized.len()).map_err(|_| UpscalingError::Integrity)?,
        8 * 1024 * 1024,
    )?;
    if existing != serialized {
        return Err(UpscalingError::Integrity);
    }
    let result = ValidatedPackage {
        path: cache.join(id.as_str()),
        audit,
    };
    for member in &result.audit.members {
        if member.materialized {
            result.read_member(&member.destination)?;
        }
    }
    Ok(Some(result))
}

fn remote_url(url: &str, redirect: bool) -> Result<(), UpscalingError> {
    let rest = url
        .strip_prefix("https://")
        .ok_or(UpscalingError::InvalidInput)?;
    let (host, path) = rest.split_once('/').ok_or(UpscalingError::InvalidInput)?;
    if host.contains(['@', ':', '\\', '%']) || url.chars().any(|c| c.is_control() || c == '\\') {
        return Err(UpscalingError::InvalidInput);
    }
    let accepted = match host {
        "github.com" => {
            path.starts_with("GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/releases/download/")
                || path.starts_with("optiscaler/OptiScaler/releases/download/")
        }
        "raw.githubusercontent.com" => {
            path.starts_with("NVIDIA/DLSS/")
                || path.starts_with("GPUOpen-LibrariesAndSDKs/FidelityFX-SDK/")
                || path.starts_with("optiscaler/OptiScaler/")
        }
        "release-assets.githubusercontent.com"
        | "objects.githubusercontent.com"
        | "github-releases.githubusercontent.com" => redirect,
        _ => false,
    };
    if !accepted {
        return Err(UpscalingError::InvalidInput);
    }
    Ok(())
}

#[cfg(feature = "upscaler-downloads")]
pub struct TransportResponse {
    pub status: u16,
    pub location: Option<String>,
    pub length: Option<u64>,
    pub body: Box<dyn Read>,
}

#[cfg(feature = "upscaler-downloads")]
pub trait Transport {
    fn get(&mut self, url: &str) -> Result<TransportResponse, UpscalingError>;
}

#[cfg(feature = "upscaler-downloads")]
pub(crate) struct HttpsTransport;

#[cfg(feature = "upscaler-downloads")]
impl Transport for HttpsTransport {
    fn get(&mut self, url: &str) -> Result<TransportResponse, UpscalingError> {
        remote_url(url, true)?;
        let response = attohttpc::get(url)
            .follow_redirects(false)
            .connect_timeout(std::time::Duration::from_secs(15))
            .read_timeout(std::time::Duration::from_secs(30))
            .timeout(std::time::Duration::from_secs(180))
            .header("Accept-Encoding", "identity")
            .send()
            .map_err(|_| UpscalingError::Integrity)?;
        let status = response.status().as_u16();
        let location = response
            .headers()
            .get("Location")
            .map(|v| v.to_str().map(str::to_owned))
            .transpose()
            .map_err(|_| UpscalingError::Integrity)?;
        let length = response
            .headers()
            .get("Content-Length")
            .map(|v| {
                v.to_str()
                    .ok()
                    .and_then(|s| s.parse::<u64>().ok())
                    .ok_or(UpscalingError::Integrity)
            })
            .transpose()?;
        Ok(TransportResponse {
            status,
            location,
            length,
            body: Box::new(response),
        })
    }
}

#[cfg(feature = "upscaler-downloads")]
fn fetch(
    source: &RemoteArtifact,
    transport: &mut impl Transport,
    output: &mut dyn Write,
) -> Result<(), UpscalingError> {
    remote_url(&source.url, false)?;
    let mut url = source.url.clone();
    for hop in 0..=MAX_REDIRECTS {
        let mut response = transport.get(&url)?;
        match response.status {
            301 | 302 | 303 | 307 | 308 if hop < MAX_REDIRECTS => {
                url = response.location.ok_or(UpscalingError::Integrity)?;
                remote_url(&url, true)?;
            }
            200 => {
                if response.length.is_some_and(|n| n != source.size)
                    || source.size > MAX_PACKAGE_BYTES
                {
                    return Err(UpscalingError::Integrity);
                }
                let mut hash = Sha256::new();
                let mut count = 0_u64;
                let mut buffer = [0; 64 * 1024];
                loop {
                    let size = response.body.read(&mut buffer)?;
                    if size == 0 {
                        break;
                    }
                    count = count
                        .checked_add(u64::try_from(size).map_err(|_| UpscalingError::Integrity)?)
                        .ok_or(UpscalingError::Integrity)?;
                    if count > source.size {
                        return Err(UpscalingError::Integrity);
                    }
                    hash.update(&buffer[..size]);
                    output.write_all(&buffer[..size])?;
                }
                if count != source.size
                    || format!("{:x}", hash.finalize()) != source.sha256.as_str()
                {
                    return Err(UpscalingError::Integrity);
                }
                return Ok(());
            }
            _ => return Err(UpscalingError::Integrity),
        }
    }
    Err(UpscalingError::Integrity)
}

/// Explicitly download a shipped package ID through an injected transport.
///
/// # Errors
/// Refuses bad redirects, HTTP errors, truncated bodies, digest failures and invalid packages.
#[cfg(feature = "upscaler-downloads")]
pub fn download_with(
    package_id: &str,
    cache: &Path,
    transport: &mut impl Transport,
) -> Result<ValidatedPackage, UpscalingError> {
    let package = selected_package(package_id)?;
    let root = cache_root(cache)?;
    let temporary = tempfile::Builder::new()
        .prefix(".download-")
        .permissions(fs::Permissions::from_mode(0o700))
        .tempdir_in(format!("/proc/self/fd/{}", root.as_raw_fd()))?;
    let mut container = tempfile::NamedTempFile::new_in(temporary.path())?;
    fetch(&package.source, transport, container.as_file_mut())?;
    container.as_file().sync_all()?;
    let mut supplements = Vec::new();
    for notice in &package.licenses {
        if let Some(source) = &notice.supplemental {
            let mut bytes = Vec::new();
            fetch(source, transport, &mut bytes)?;
            supplements.push((notice.path.clone(), bytes));
        }
    }
    let temporary_name = temporary
        .path()
        .file_name()
        .ok_or(UpscalingError::UnsafePath)?;
    let container_name = container
        .path()
        .file_name()
        .ok_or(UpscalingError::UnsafePath)?;
    import_catalog(
        &cache.join(temporary_name).join(container_name),
        package_id,
        cache,
        &supplements,
    )
}

/// Production downloads retain TLS verification and accept only shipped package IDs.
///
/// # Errors
/// Returns the same structured failures as [`download_with`].
#[cfg(feature = "upscaler-downloads")]
pub fn download(package_id: &str, cache: &Path) -> Result<ValidatedPackage, UpscalingError> {
    download_with(package_id, cache, &mut HttpsTransport)
}

#[cfg(test)]
#[path = "../../tests/common/dlss.rs"]
mod cache_fixture;

#[cfg(test)]
mod tests {
    use super::*;

    fn persisted_fixture() -> (tempfile::TempDir, CatalogPackage, ValidatedPackage) {
        let temporary = tempfile::tempdir().unwrap();
        let cache = temporary.path().join("cache");
        fs::create_dir(&cache).unwrap();
        fs::set_permissions(&cache, fs::Permissions::from_mode(0o700)).unwrap();
        let mut bytes = cache_fixture::versioned_dll(true);
        bytes[0x96..0x98].copy_from_slice(&0x2022_u16.to_le_bytes());
        let metadata = inspect_bytes(&bytes);
        let game = cache_fixture::steam_game(temporary.path(), "12345", "Cache Fixture");
        let input = game.join("nvngx_dlss.dll");
        fs::write(&input, &bytes).unwrap();
        let mut package = selected_package("nvidia-v3.1.30-dlss_sr").unwrap();
        package.id = "fixture-catalog-sr".to_owned();
        package.source.size = u64::try_from(bytes.len()).unwrap();
        package.source.sha256 = Sha256Digest::of_bytes(&bytes);
        let member = &mut package.members[0];
        member.size = package.source.size;
        member.sha256 = package.source.sha256.clone();
        member.machine = metadata.machine;
        member.file_version = metadata.file_version;
        let notice = b"fixture pinned license".to_vec();
        let source = package.licenses[0].supplemental.as_mut().unwrap();
        source.size = u64::try_from(notice.len()).unwrap();
        source.sha256 = Sha256Digest::of_bytes(&notice);
        let validated = publish(
            &input,
            Some(&package),
            &cache,
            "curated upstream bytes; runtime not observed",
            &[("LICENSE.txt".to_owned(), notice)],
        )
        .unwrap();
        (temporary, package, validated)
    }

    #[test]
    fn persisted_catalog_cache_reopens_published_fixture_after_handle_drop() {
        // Given the real catalog-publication pipeline with pinned synthetic PE bytes.
        let (temporary, package, validated) = persisted_fixture();
        let audit = validated.audit().clone();
        let bytes = validated.read_member("nvngx_dlss.dll").unwrap();
        let original_path = validated.cache_path().to_path_buf();
        drop(validated);
        // When reopening from only the trusted catalog and persisted cache.
        let reopened = open_cached_package(&package, &temporary.path().join("cache"))
            .unwrap()
            .unwrap();
        // Then the canonical address, full audit and verified payload are unchanged.
        assert_eq!(reopened.cache_path(), original_path);
        assert_eq!(reopened.audit(), &audit);
        assert_eq!(reopened.read_member("nvngx_dlss.dll").unwrap(), bytes);
        assert_eq!(
            reopened.read_member("LICENSE.txt").unwrap(),
            b"fixture pinned license"
        );
    }

    #[test]
    fn persisted_catalog_cache_absence_is_not_success() {
        // Given a private empty cache and a shipped package ID.
        let cache = tempfile::tempdir().unwrap();
        fs::set_permissions(cache.path(), fs::Permissions::from_mode(0o700)).unwrap();
        // When checking the persisted catalog cache without acquisition.
        let result = open_cached_catalog("nvidia-v3.1.30-dlss_sr", cache.path()).unwrap();
        // Then callers receive absence, not a fabricated validated package.
        assert!(result.is_none());
    }

    #[test]
    fn persisted_catalog_cache_refuses_tampered_manifest_payload_and_notice() {
        for name in ["manifest.json", "nvngx_dlss.dll", "LICENSE.txt"] {
            // Given an otherwise valid persisted package with one altered file.
            let (temporary, package, validated) = persisted_fixture();
            fs::write(validated.cache_path().join(name), b"tampered").unwrap();
            // When reopening.
            let error = open_cached_package(&package, &temporary.path().join("cache")).unwrap_err();
            // Then corruption is an error, never cache absence/download fallback.
            assert!(
                matches!(error, UpscalingError::Integrity),
                "{name}: {error}"
            );
        }
    }

    #[test]
    fn persisted_catalog_cache_refuses_forged_self_consistent_audit() {
        // Given changed local audit metadata even with genuine cached bytes.
        let (temporary, package, validated) = persisted_fixture();
        let mut forged = validated.audit().clone();
        forged.members[0].production = !forged.members[0].production;
        fs::write(
            validated.cache_path().join("manifest.json"),
            serde_json::to_vec(&forged).unwrap(),
        )
        .unwrap();
        // When reopening against the shipped-catalog shape.
        let error = open_cached_package(&package, &temporary.path().join("cache")).unwrap_err();
        // Then local metadata cannot grant materialization/component authority.
        assert!(matches!(error, UpscalingError::Integrity));
    }

    #[test]
    fn persisted_catalog_cache_refuses_linked_or_missing_payloads() {
        for linked in [true, false] {
            // Given a cache member removed or replaced by a symlink to exact bytes.
            let (temporary, package, validated) = persisted_fixture();
            let path = validated.cache_path().join("nvngx_dlss.dll");
            let original = temporary.path().join("retained.dll");
            fs::rename(&path, &original).unwrap();
            if linked {
                std::os::unix::fs::symlink(&original, &path).unwrap();
            }
            // When reopening an address that is present.
            let result = open_cached_package(&package, &temporary.path().join("cache"));
            // Then even byte-identical linked content and missing members fail closed.
            assert!(result.is_err());
        }
    }

    #[test]
    fn descriptor_relative_staging_is_an_independent_regular_file() {
        // Given private temporary roots and a regular local source.
        let input = tempfile::TempDir::new().unwrap();
        let cache = tempfile::Builder::new()
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir()
            .unwrap();
        let source = input.path().join("source.dll");
        fs::write(&source, b"source").unwrap();
        let source_file = anchored(&source, false).expect("source anchor");
        let root = cache_root(cache.path()).expect("cache anchor");
        let path = format!("/proc/self/fd/{}", root.as_raw_fd());
        let staging = tempfile::Builder::new()
            .prefix(".acquiring-")
            .permissions(fs::Permissions::from_mode(0o700))
            .tempdir_in(path)
            .unwrap();
        let name = staging.path().file_name().unwrap().to_str().unwrap();
        let staging_root = child_directory(&root, name, false).expect("staging anchor");
        // When a destination is created through its owning descriptor.
        let mut output = payload_file(&staging_root, "source.dll", true).expect("payload creation");
        output.write_all(b"copy").unwrap();
        // Then it is independent of the source and remains rooted in staging.
        assert_eq!(source_file.metadata().unwrap().len(), 6);
        assert_eq!(output.metadata().unwrap().len(), 4);
        assert_ne!(
            source_file.metadata().unwrap().ino(),
            output.metadata().unwrap().ino()
        );
    }

    #[cfg(feature = "upscaler-downloads")]
    #[test]
    fn injected_loopback_subscribes_before_response_and_joins() {
        use std::net::TcpListener;
        use std::sync::mpsc;
        use std::time::Duration;

        struct WireTransport {
            bytes: Vec<u8>,
        }
        impl Transport for WireTransport {
            fn get(&mut self, _: &str) -> Result<TransportResponse, UpscalingError> {
                let listener = TcpListener::bind(("127.0.0.1", 0))?;
                let address = listener.local_addr()?;
                // Both subscriptions exist before triggering the HTTP request.
                let (accepted, acceptance) = mpsc::channel();
                let (release, response_ready) = mpsc::channel();
                let bytes = self.bytes.clone();
                let server = std::thread::spawn(move || -> std::io::Result<()> {
                    let (mut stream, _) = listener.accept()?;
                    stream.set_read_timeout(Some(Duration::from_secs(5)))?;
                    stream.set_write_timeout(Some(Duration::from_secs(5)))?;
                    let mut request = Vec::new();
                    let mut buffer = [0; 512];
                    while !request.ends_with(b"\r\n\r\n") {
                        let size = stream.read(&mut buffer)?;
                        if size == 0 || request.len() + size > 8192 {
                            return Err(std::io::Error::other("invalid fixture request"));
                        }
                        request.extend(&buffer[..size]);
                    }
                    accepted
                        .send(())
                        .map_err(|_| std::io::Error::other("observer dropped"))?;
                    response_ready
                        .recv_timeout(Duration::from_secs(5))
                        .map_err(|_| std::io::Error::other("response event missing"))?;
                    write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        bytes.len()
                    )?;
                    stream.write_all(&bytes)?;
                    stream.shutdown(std::net::Shutdown::Both)?;
                    Ok(())
                });
                let client = std::thread::spawn(move || {
                    attohttpc::get(format!("http://{address}/fixture"))
                        .timeout(Duration::from_secs(5))
                        .send()
                });
                acceptance
                    .recv_timeout(Duration::from_secs(5))
                    .expect("request acceptance event");
                release.send(()).expect("subscribed response event");
                let response = client
                    .join()
                    .expect("client joined")
                    .map_err(|_| UpscalingError::Integrity)?;
                server.join().expect("server joined")?;
                println!(
                    "TASK3_CLEANUP loopback_response_subscribed=true server_shutdown=true server_joined=true client_joined=true"
                );
                let length = response
                    .headers()
                    .get("Content-Length")
                    .and_then(|h| h.to_str().ok())
                    .and_then(|n| n.parse().ok());
                Ok(TransportResponse {
                    status: response.status().as_u16(),
                    location: None,
                    length,
                    body: Box::new(response),
                })
            }
        }

        // Given exact tiny bytes and a transport whose loopback URL never enters production.
        let bytes = b"tiny immutable response".to_vec();
        let source = RemoteArtifact {
            url: "https://raw.githubusercontent.com/NVIDIA/DLSS/374959484e79a640feaba44c93ac8cfb0a03f5b5/lib/Windows_x86_64/rel/nvngx_dlss.dll".to_owned(),
            size: u64::try_from(bytes.len()).unwrap(), sha256: Sha256Digest::of_bytes(&bytes),
            digest_provenance: "fixture".to_owned(),
        };
        let mut transport = WireTransport {
            bytes: bytes.clone(),
        };
        let mut output = Vec::new();
        // When the real bounded fetch loop reads the subscribed response.
        fetch(&source, &mut transport, &mut output).unwrap();
        // Then measured bytes and digest, not HTTP status, decide success.
        assert_eq!(output, bytes);
    }

    #[cfg(feature = "upscaler-downloads")]
    #[test]
    fn correct_length_wrong_digest_is_still_integrity_failure() {
        struct Reply;
        impl Transport for Reply {
            fn get(&mut self, _: &str) -> Result<TransportResponse, UpscalingError> {
                Ok(TransportResponse {
                    status: 200,
                    location: None,
                    length: Some(4),
                    body: Box::new(std::io::Cursor::new(b"evil")),
                })
            }
        }
        // Given a success response of the exact size but different bytes.
        let source = RemoteArtifact {
            url: "https://raw.githubusercontent.com/NVIDIA/DLSS/374959484e79a640feaba44c93ac8cfb0a03f5b5/LICENSE.txt".to_owned(),
            size: 4, sha256: Sha256Digest::of_bytes(b"good"), digest_provenance: "fixture".to_owned(),
        };
        // When fetched.
        let error = fetch(&source, &mut Reply, &mut Vec::new()).unwrap_err();
        // Then an HTTP 200 and matching length cannot bypass SHA-256.
        assert!(matches!(error, UpscalingError::Integrity));
    }
}
