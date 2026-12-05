//! Local-only app logging and panic dumps under the ProtonBuddy data directory.
//!
//! Network upload is intentionally absent from the panic path.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use tracing_subscriber::{EnvFilter, fmt, layer::SubscriberExt, util::SubscriberInitExt};

static FILE_GUARD: OnceLock<tracing_appender::non_blocking::WorkerGuard> = OnceLock::new();

/// `$XDG_DATA_HOME/protonbuddy` (or a relative fallback when XDG is unavailable).
pub fn data_dir() -> PathBuf {
    dirs::data_dir()
        .map(|d| d.join("protonbuddy"))
        .unwrap_or_else(|| PathBuf::from("protonbuddy"))
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn crashes_dir() -> PathBuf {
    data_dir().join("crashes")
}

pub fn app_log_path() -> PathBuf {
    logs_dir().join("app.log")
}

/// Initialize stderr + rolling file logging and install a local-only panic hook.
///
/// Safe to call once from the GPUI app or the CLI. Subsequent calls are no-ops
/// for the subscriber; the panic hook is only installed on the first call.
pub fn init() {
    let _ = fs::create_dir_all(logs_dir());
    let _ = fs::create_dir_all(crashes_dir());

    let file_appender = tracing_appender::rolling::never(logs_dir(), "app.log");
    let (non_blocking, guard) = tracing_appender::non_blocking(file_appender);
    let _ = FILE_GUARD.set(guard);

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    let stderr_layer = fmt::layer().with_writer(std::io::stderr).with_ansi(true);
    let file_layer = fmt::layer().with_writer(non_blocking).with_ansi(false);

    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(stderr_layer)
        .with(file_layer)
        .try_init();

    install_panic_hook();

    #[cfg(unix)]
    {
        let _ = restrict_mode(&app_log_path(), 0o600);
    }
}

fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let _ = write_panic_dump(info);
        previous(info);
    }));
}

fn write_panic_dump(info: &std::panic::PanicHookInfo<'_>) -> Result<(), String> {
    let dir = crashes_dir();
    fs::create_dir_all(&dir).map_err(|e| format!("create crashes dir: {e}"))?;

    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let path = dir.join(format!("crash-{stamp}.txt"));

    let mut body = String::new();
    body.push_str(&format!("panic at unix_secs={stamp}\n"));
    body.push_str(&format!("{info}\n"));
    let backtrace = std::backtrace::Backtrace::force_capture();
    body.push_str("backtrace:\n");
    body.push_str(&format!("{backtrace}\n"));

    write_restricted(&path, body.as_bytes())?;
    Ok(())
}

/// List pending crash dump paths (newest first).
pub fn pending_crashes() -> Vec<PathBuf> {
    let dir = crashes_dir();
    let mut entries = match fs::read_dir(&dir) {
        Ok(rd) => rd
            .filter_map(|e| e.ok())
            .map(|e| e.path())
            .filter(|p| {
                p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("txt"))
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.starts_with("crash-"))
            })
            .collect::<Vec<_>>(),
        Err(_) => Vec::new(),
    };
    entries.sort_by(|a, b| b.cmp(a));
    entries
}

/// Stable identity for a crash dump: `name:mtime_secs:len`.
///
/// Used so the post-crash consent dialog can treat a dump as handled after
/// "Not now" / "Send report" without relying on global consent alone.
pub fn crash_dump_id(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let meta = fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some(format!("{name}:{mtime}:{}", meta.len()))
}

/// Newest pending crash that is not in `handled_ids` (newest first scan).
pub fn newest_unhandled_crash(handled_ids: &[String]) -> Option<(PathBuf, String)> {
    for path in pending_crashes() {
        let Some(id) = crash_dump_id(&path) else {
            continue;
        };
        if !handled_ids.iter().any(|h| h == &id) {
            return Some((path, id));
        }
    }
    None
}

/// Read the newest crash dump, if any.
pub fn latest_crash_text() -> Option<(PathBuf, String)> {
    let path = pending_crashes().into_iter().next()?;
    let text = fs::read_to_string(&path).ok()?;
    Some((path, text))
}

/// Archive (rename) a crash file after a successful upload or user discard.
pub fn archive_crash(path: &Path) -> Result<(), String> {
    let dir = crashes_dir().join("sent");
    fs::create_dir_all(&dir).map_err(|e| format!("create archive dir: {e}"))?;
    let name = path
        .file_name()
        .ok_or_else(|| "crash path missing file name".to_string())?;
    let dest = dir.join(name);
    fs::rename(path, &dest).map_err(|e| format!("archive crash: {e}"))?;
    Ok(())
}

/// Read the last `max_bytes` of the app log (or empty if missing).
pub fn read_log_tail(max_bytes: u64) -> String {
    read_tail(&app_log_path(), max_bytes).unwrap_or_default()
}

fn read_tail(path: &Path, max_bytes: u64) -> Result<String, String> {
    let meta = fs::metadata(path).map_err(|e| e.to_string())?;
    let len = meta.len();
    let start = len.saturating_sub(max_bytes);
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    if start > 0 {
        use std::io::Seek;
        file.seek(std::io::SeekFrom::Start(start))
            .map_err(|e| e.to_string())?;
    }
    let mut buf = String::new();
    use std::io::Read;
    file.read_to_string(&mut buf).map_err(|e| e.to_string())?;
    Ok(buf)
}

pub(crate) fn write_restricted(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create parent: {e}"))?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .mode(0o600)
            .open(path)
            .map_err(|e| format!("open restricted file: {e}"))?;
        file.write_all(bytes)
            .map_err(|e| format!("write restricted file: {e}"))?;
        file.sync_all()
            .map_err(|e| format!("sync restricted file: {e}"))?;
    }
    #[cfg(not(unix))]
    {
        fs::write(path, bytes).map_err(|e| format!("write file: {e}"))?;
    }
    Ok(())
}

#[cfg(unix)]
fn restrict_mode(path: &Path, mode: u32) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    if !path.exists() {
        return Ok(());
    }
    let perms = fs::Permissions::from_mode(mode);
    fs::set_permissions(path, perms).map_err(|e| e.to_string())
}

#[cfg(test)]
pub static TEST_XDG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_crashes_lists_only_crash_txt() {
        let _guard = TEST_XDG_LOCK.lock().unwrap();
        let tmp = tempfile::TempDir::new().unwrap();
        unsafe {
            std::env::set_var("XDG_DATA_HOME", tmp.path());
        }
        let dir = crashes_dir();
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("crash-100.txt"), "a").unwrap();
        fs::write(dir.join("crash-200.txt"), "b").unwrap();
        fs::write(dir.join("notes.txt"), "nope").unwrap();
        fs::write(dir.join("crash-300.log"), "nope").unwrap();

        let pending = pending_crashes();
        assert_eq!(pending.len(), 2);
        assert!(pending[0].ends_with("crash-200.txt"));
        assert!(pending[1].ends_with("crash-100.txt"));
        unsafe {
            std::env::remove_var("XDG_DATA_HOME");
        }
    }

    #[test]
    fn crash_dump_id_includes_name_mtime_and_len() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("crash-42.txt");
        fs::write(&path, b"panic").unwrap();
        let id = crash_dump_id(&path).expect("id");
        assert!(id.starts_with("crash-42.txt:"), "{id}");
        assert!(id.ends_with(":5"), "{id}");
    }

    #[test]
    fn newest_unhandled_crash_skips_handled_ids() {
        let _guard = TEST_XDG_LOCK.lock().unwrap();
        let tmp = tempfile::TempDir::new().unwrap();
        unsafe {
            std::env::set_var("XDG_DATA_HOME", tmp.path());
        }
        let dir = crashes_dir();
        fs::create_dir_all(&dir).unwrap();
        let older = dir.join("crash-100.txt");
        let newer = dir.join("crash-200.txt");
        fs::write(&older, "older").unwrap();
        fs::write(&newer, "newer").unwrap();

        let newer_id = crash_dump_id(&newer).unwrap();
        let older_id = crash_dump_id(&older).unwrap();

        let (path, id) = newest_unhandled_crash(&[]).unwrap();
        assert_eq!(path, newer);
        assert_eq!(id, newer_id);

        let (path, id) = newest_unhandled_crash(&[newer_id.clone()]).unwrap();
        assert_eq!(path, older);
        assert_eq!(id, older_id);

        assert!(newest_unhandled_crash(&[newer_id, older_id]).is_none());
        unsafe {
            std::env::remove_var("XDG_DATA_HOME");
        }
    }

    #[test]
    fn write_restricted_sets_0600_on_unix() {
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("secret.txt");
        write_restricted(&path, b"token").unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}
