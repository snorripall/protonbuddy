use std::env;
use std::fs;
use std::path::{Path, PathBuf};

/// How this binary was installed — gates self-apply vs notify-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallChannel {
    /// Running from an AppImage (`$APPIMAGE` points at a regular file).
    AppImage { path: PathBuf },
    /// Snap confinement (`$SNAP` set).
    Snap,
    /// Flatpak sandbox (`$FLATPAK_ID` or `/.flatpak-info`).
    Flatpak,
    /// System package under `/usr` (deb/rpm/distro).
    SystemPackage,
    /// Unpackaged binary elsewhere (portable / dev build).
    Bare { path: PathBuf },
}

impl InstallChannel {
    /// MVP: only AppImage installs may self-apply a verified replacement.
    pub fn can_self_update(&self) -> bool {
        match self {
            Self::AppImage { path } => is_writable_file(path),
            Self::Snap | Self::Flatpak | Self::SystemPackage | Self::Bare { .. } => false,
        }
    }

    /// Path to replace when [`Self::can_self_update`] is true.
    pub fn apply_target(&self) -> Option<&Path> {
        match self {
            Self::AppImage { path } if is_writable_file(path) => Some(path.as_path()),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AppImage { .. } => "appimage",
            Self::Snap => "snap",
            Self::Flatpak => "flatpak",
            Self::SystemPackage => "system",
            Self::Bare { .. } => "bare",
        }
    }
}

/// Probe process environment + filesystem for channel detection (injectable in tests).
pub trait ChannelEnv {
    fn var(&self, key: &str) -> Option<String>;
    fn path_is_file(&self, path: &Path) -> bool;
    fn flatpak_info_exists(&self) -> bool;
}

/// Live environment probe.
pub struct ProcessEnv;

impl ChannelEnv for ProcessEnv {
    fn var(&self, key: &str) -> Option<String> {
        env::var(key).ok()
    }

    fn path_is_file(&self, path: &Path) -> bool {
        path.is_file()
    }

    fn flatpak_info_exists(&self) -> bool {
        Path::new("/.flatpak-info").is_file()
    }
}

/// Detect the install channel for the running process.
pub fn detect_channel() -> InstallChannel {
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("/proc/self/exe"));
    detect_channel_with(&ProcessEnv, &exe)
}

/// Detect channel from an injectable environment and known `current_exe` path.
pub fn detect_channel_with(env: &impl ChannelEnv, current_exe: &Path) -> InstallChannel {
    if let Some(raw) = env.var("APPIMAGE") {
        let path = PathBuf::from(raw);
        if env.path_is_file(&path) {
            return InstallChannel::AppImage { path };
        }
    }

    if env.var("SNAP").is_some() {
        return InstallChannel::Snap;
    }

    if env.var("FLATPAK_ID").is_some() || env.flatpak_info_exists() {
        return InstallChannel::Flatpak;
    }

    if is_under_usr(current_exe) {
        return InstallChannel::SystemPackage;
    }

    InstallChannel::Bare {
        path: current_exe.to_path_buf(),
    }
}

fn is_under_usr(path: &Path) -> bool {
    path.starts_with("/usr")
}

fn is_writable_file(path: &Path) -> bool {
    let Ok(meta) = fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    // Opening read+write without truncating is the practical writability check.
    fs::OpenOptions::new()
        .write(true)
        .read(true)
        .open(path)
        .is_ok()
}

#[cfg(test)]
mod channel_tests {
    use super::*;
    use std::collections::HashMap;

    struct MapEnv {
        vars: HashMap<&'static str, String>,
        files: Vec<PathBuf>,
        flatpak_info: bool,
    }

    impl ChannelEnv for MapEnv {
        fn var(&self, key: &str) -> Option<String> {
            self.vars.get(key).cloned()
        }

        fn path_is_file(&self, path: &Path) -> bool {
            self.files.iter().any(|p| p == path)
        }

        fn flatpak_info_exists(&self) -> bool {
            self.flatpak_info
        }
    }

    #[test]
    fn prefers_appimage_when_file_exists() {
        let appimage = PathBuf::from("/home/user/ProtonBuddy.AppImage");
        let env = MapEnv {
            vars: HashMap::from([
                ("APPIMAGE", appimage.to_string_lossy().into_owned()),
                ("SNAP", "/snap/protonbuddy/x1".into()),
            ]),
            files: vec![appimage.clone()],
            flatpak_info: true,
        };
        assert_eq!(
            detect_channel_with(&env, Path::new("/usr/bin/protonbuddy")),
            InstallChannel::AppImage { path: appimage }
        );
    }

    #[test]
    fn detects_snap_without_appimage() {
        let env = MapEnv {
            vars: HashMap::from([("SNAP", "/snap/protonbuddy/x1".into())]),
            files: vec![],
            flatpak_info: false,
        };
        assert_eq!(
            detect_channel_with(&env, Path::new("/snap/protonbuddy/x1/bin/protonbuddy")),
            InstallChannel::Snap
        );
        assert!(!InstallChannel::Snap.can_self_update());
    }

    #[test]
    fn detects_flatpak_via_id() {
        let env = MapEnv {
            vars: HashMap::from([("FLATPAK_ID", "app.protonbuddy.ProtonBuddy".into())]),
            files: vec![],
            flatpak_info: false,
        };
        assert_eq!(
            detect_channel_with(&env, Path::new("/app/bin/protonbuddy")),
            InstallChannel::Flatpak
        );
    }

    #[test]
    fn detects_flatpak_via_info_file() {
        let env = MapEnv {
            vars: HashMap::new(),
            files: vec![],
            flatpak_info: true,
        };
        assert_eq!(
            detect_channel_with(&env, Path::new("/app/bin/protonbuddy")),
            InstallChannel::Flatpak
        );
    }

    #[test]
    fn detects_system_package_under_usr() {
        let env = MapEnv {
            vars: HashMap::new(),
            files: vec![],
            flatpak_info: false,
        };
        assert_eq!(
            detect_channel_with(&env, Path::new("/usr/bin/protonbuddy")),
            InstallChannel::SystemPackage
        );
        assert!(!InstallChannel::SystemPackage.can_self_update());
    }

    #[test]
    fn detects_bare_elsewhere() {
        let exe = PathBuf::from("/home/user/bin/protonbuddy");
        let env = MapEnv {
            vars: HashMap::new(),
            files: vec![],
            flatpak_info: false,
        };
        assert_eq!(
            detect_channel_with(&env, &exe),
            InstallChannel::Bare { path: exe }
        );
        assert!(!InstallChannel::Bare {
            path: PathBuf::from("/tmp/x")
        }
        .can_self_update());
    }

    #[test]
    fn ignores_appimage_env_when_missing_file() {
        let env = MapEnv {
            vars: HashMap::from([("APPIMAGE", "/missing/ProtonBuddy.AppImage".into())]),
            files: vec![],
            flatpak_info: false,
        };
        assert_eq!(
            detect_channel_with(&env, Path::new("/usr/bin/protonbuddy")),
            InstallChannel::SystemPackage
        );
    }
}
