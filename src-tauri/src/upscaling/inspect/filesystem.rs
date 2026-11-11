use super::super::types::{FilesystemIdentity, InspectionEvidence, MAX_DLL_BYTES};
use super::{PeInspection, inspect_bytes};
use rustix::fs::{Mode, OFlags, openat};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

pub(super) fn identity(metadata: &fs::Metadata) -> FilesystemIdentity {
    FilesystemIdentity {
        device: metadata.dev(),
        inode: metadata.ino(),
    }
}

// Resolve each ancestor from the held root, without following mutable links.
pub(super) fn open_relative(root: &File, relative: &Path, directory: bool) -> io::Result<File> {
    let mut current = root.try_clone()?;
    let mut components = relative.components().peekable();
    while let Some(component) = components.next() {
        let Component::Normal(name) = component else {
            return Err(io::ErrorKind::InvalidInput.into());
        };
        let mut flags = OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC;
        if directory || components.peek().is_some() {
            flags |= OFlags::DIRECTORY;
        }
        current = File::from(openat(&current, name, flags, Mode::empty())?);
    }
    Ok(current)
}

pub(super) fn descriptor_path(file: &File) -> PathBuf {
    PathBuf::from(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

fn same_content_metadata(a: &fs::Metadata, b: &fs::Metadata) -> bool {
    a.dev() == b.dev()
        && a.ino() == b.ino()
        && a.len() == b.len()
        && a.mtime() == b.mtime()
        && a.mtime_nsec() == b.mtime_nsec()
        && a.ctime() == b.ctime()
        && a.ctime_nsec() == b.ctime_nsec()
}

pub(super) fn read_dll(
    root: &File,
    path: &Path,
    inspected: &mut HashMap<(u64, u64), (fs::Metadata, PeInspection)>,
) -> io::Result<PeInspection> {
    let file = open_relative(root, path, false)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let key = (metadata.dev(), metadata.ino());
    if let Some((previous, inspection)) = inspected.get(&key)
        && same_content_metadata(previous, &metadata)
    {
        return Ok(inspection.clone());
    }
    if metadata.len() > MAX_DLL_BYTES {
        return Ok(PeInspection {
            evidence: vec![InspectionEvidence::Inconclusive],
            ..PeInspection::default()
        });
    }
    let mut bytes = Vec::new();
    (&file).take(MAX_DLL_BYTES + 1).read_to_end(&mut bytes)?;
    let mut inspection = inspect_bytes(&bytes);
    if !same_content_metadata(&metadata, &file.metadata()?) {
        inspection = PeInspection {
            evidence: vec![InspectionEvidence::Inconclusive],
            ..PeInspection::default()
        };
    } else {
        inspected.insert(key, (metadata, inspection.clone()));
    }
    Ok(inspection)
}
