use super::super::types::{
    CandidateId, EntryAuthority, InspectionEvidence, LibraryComponent, RelativePathBytes,
    ScanCompleteness, Sha256Digest,
};
use super::filesystem::{descriptor_path, identity, open_relative, read_dll};
use super::{InspectedCandidate, Inspection, PeInspection, candidate_kind, dlss_feature};
use crate::dlss::{DlssLibrary, DlssScanStatus};
use rustix::fs::{Mode, OFlags};
use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

pub(super) fn scan_selected(install_dir: &Path, include_fsr: bool) -> Inspection {
    let mut result = Inspection::default();
    let root = match install_dir.canonicalize() {
        Ok(root) if root.is_dir() => root,
        Ok(_) | Err(_) => {
            result.inventory.scan = ScanCompleteness::Unavailable;
            return result;
        }
    };
    let root_file = match rustix::fs::open(
        &root,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    ) {
        Ok(file) => File::from(file),
        Err(_) => {
            result.inventory.scan = ScanCompleteness::Partial;
            result.legacy.scan = DlssScanStatus::Partial;
            return result;
        }
    };
    result.inventory.scan = ScanCompleteness::Complete;
    result.legacy.scan = DlssScanStatus::Complete;
    let mut binding = root.as_os_str().as_bytes().to_vec();
    if let Ok(metadata) = root_file.metadata() {
        binding.extend_from_slice(&metadata.dev().to_le_bytes());
        binding.extend_from_slice(&metadata.ino().to_le_bytes());
    }
    let initial_scan = Sha256Digest::of_bytes(&binding);
    let mut directories = vec![PathBuf::new()];
    let mut visited = HashSet::from([PathBuf::new()]);
    let mut discovered = Vec::new();
    let mut inspected = HashMap::new();
    while let Some(directory) = directories.pop() {
        let directory_file = match open_relative(&root_file, &directory, true) {
            Ok(file) => file,
            Err(_) => {
                result.incomplete("directory_unreadable", true);
                continue;
            }
        };
        let entries = match fs::read_dir(descriptor_path(&directory_file)) {
            Ok(entries) => entries,
            Err(_) => {
                result.incomplete("directory_unreadable", true);
                continue;
            }
        };
        for entry in entries {
            let entry = match entry {
                Ok(entry) => entry,
                Err(_) => {
                    result.incomplete("entry_unreadable", true);
                    continue;
                }
            };
            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(_) => {
                    result.incomplete("entry_unreadable", true);
                    continue;
                }
            };
            let relative = directory.join(entry.file_name());
            let component = candidate_kind(&entry.file_name().to_string_lossy(), include_fsr);
            if let Some(component) = component
                && !file_type.is_file()
                && !file_type.is_symlink()
            {
                result.incomplete("candidate_not_regular", dlss_feature(component).is_some());
                continue;
            }
            if file_type.is_dir() {
                if visited.insert(relative.clone()) {
                    directories.push(relative);
                }
                continue;
            }
            let mut read_relative = relative.clone();
            if file_type.is_symlink() {
                match entry.path().canonicalize() {
                    Ok(target) if target.starts_with(&root) && target.is_dir() => {
                        if let Some(component) = component {
                            result.incomplete(
                                "candidate_not_regular",
                                dlss_feature(component).is_some(),
                            );
                            continue;
                        }
                        if let Ok(target) = target.strip_prefix(&root)
                            && visited.insert(target.to_path_buf())
                        {
                            directories.push(target.to_path_buf());
                        }
                        continue;
                    }
                    Ok(target) if target.starts_with(&root) && target.is_file() => {
                        match target.strip_prefix(&root) {
                            Ok(target) => read_relative = target.to_path_buf(),
                            Err(_) => {
                                result.incomplete("link_unresolved", true);
                                continue;
                            }
                        }
                    }
                    Ok(_) | Err(_) => {
                        result.incomplete("link_external_or_dangling", true);
                        continue;
                    }
                }
            }
            let Some(component) = component else {
                continue;
            };
            let inspection = match read_dll(&root_file, &read_relative, &mut inspected) {
                Ok(inspection) => inspection,
                Err(_) => {
                    result.incomplete("dll_unreadable", dlss_feature(component).is_some());
                    PeInspection::default()
                }
            };
            if !inspection.complete {
                result.incomplete("binary_inspection_inconclusive", false);
            }
            let display = relative.to_string_lossy().into_owned();
            if let Some(feature) = dlss_feature(component) {
                result.legacy.libraries.push(DlssLibrary {
                    feature,
                    path: display.clone(),
                    version: inspection.file_version.clone(),
                });
            }
            let raw = relative.as_os_str().as_bytes().to_vec();
            let mut evidence = vec![InspectionEvidence::FilenameCandidate];
            evidence.extend(inspection.evidence);
            if !inspection.complete && !evidence.contains(&InspectionEvidence::Inconclusive) {
                evidence.push(InspectionEvidence::Inconclusive);
            }
            let library = LibraryComponent {
                id: CandidateId::for_path(&initial_scan, &raw, component),
                relative_display_path: display,
                component,
                machine: inspection.machine,
                file_version: inspection.file_version,
                sha256: inspection.sha256,
                evidence,
                managed: Default::default(),
            };
            let authority = match (
                RelativePathBytes::try_from(raw.clone()),
                directory_file.metadata(),
                fs::symlink_metadata(entry.path()),
            ) {
                (Ok(relative_path), Ok(parent), Ok(entry)) => Some(EntryAuthority {
                    relative_path,
                    parent: identity(&parent),
                    entry: Some(identity(&entry)),
                }),
                _ => {
                    result.incomplete("candidate_authority_unavailable", false);
                    None
                }
            };
            discovered.push((raw, library, authority));
        }
    }
    discovered.sort_by(|a, b| a.0.cmp(&b.0));
    for (raw, library, _) in &discovered {
        binding.extend_from_slice(&u64::try_from(raw.len()).unwrap_or(u64::MAX).to_le_bytes());
        binding.extend_from_slice(raw);
        if let Some(hash) = &library.sha256 {
            binding.extend_from_slice(hash.as_str().as_bytes());
        }
    }
    let scan_id = Sha256Digest::of_bytes(&binding);
    for (raw, mut library, authority) in discovered {
        library.id = CandidateId::for_path(&scan_id, &raw, library.component);
        if let Some(authority) = authority {
            result.candidates.push(InspectedCandidate {
                id: library.id.clone(),
                authority,
            });
        }
        result.inventory.libraries.push(library);
    }
    result.inventory.scan_id = Some(scan_id);
    result
        .inventory
        .libraries
        .sort_by(|a, b| a.relative_display_path.cmp(&b.relative_display_path));
    result.legacy.libraries.sort_by(|a, b| a.path.cmp(&b.path));
    result
}
