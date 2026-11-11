use super::{DlssInfo, DlssMode, DlssStatus};
use serde::Deserialize;
use std::fs;
use std::io::Read;
use std::path::Path;

#[derive(Deserialize)]
struct Settings {
    data: Vec<Group>,
}

#[derive(Deserialize)]
struct Group {
    group_name: String,
    options: Vec<Setting>,
}

#[derive(Deserialize)]
struct Setting {
    name: String,
    #[serde(flatten)]
    kind: SettingKind,
}

#[derive(Deserialize)]
#[serde(tag = "type")]
enum SettingKind {
    #[serde(rename = "string_list")]
    StringList {
        value: Option<String>,
        index: Option<usize>,
        values: Option<Vec<String>>,
    },
    #[serde(rename = "bool")]
    Bool { value: Option<bool> },
    #[serde(other)]
    Other,
}

impl Setting {
    fn selection(&self) -> Option<&str> {
        match &self.kind {
            SettingKind::StringList {
                value,
                index,
                values,
            } => {
                let indexed = match (index, values) {
                    (Some(index), Some(values)) => Some(values.get(*index)?.as_str()),
                    (Some(_), None) | (None, Some(_)) | (None, None) => None,
                };
                match (value.as_deref(), indexed) {
                    (Some(value), Some(indexed)) if value == indexed => Some(value),
                    (Some(_), Some(_)) => None,
                    (Some(value), None) => Some(value),
                    (None, indexed) => indexed,
                }
            }
            SettingKind::Bool { .. } | SettingKind::Other => None,
        }
    }

    fn boolean_status(&self) -> DlssStatus {
        match self.kind {
            SettingKind::Bool { value: Some(true) } => DlssStatus::Enabled,
            SettingKind::Bool { value: Some(false) } => DlssStatus::Disabled,
            SettingKind::Bool { value: None }
            | SettingKind::StringList { .. }
            | SettingKind::Other => DlssStatus::Unknown,
        }
    }
}

impl Settings {
    fn setting(&self, group: &str, name: &str) -> Option<&Setting> {
        let mut settings = self
            .data
            .iter()
            .filter(|entry| entry.group_name == group)
            .flat_map(|entry| &entry.options)
            .filter(|setting| setting.name == name);
        let setting = settings.next()?;
        if settings.next().is_some() {
            None
        } else {
            Some(setting)
        }
    }

    fn mode(&self) -> DlssMode {
        let presets = "/graphics/presets";
        let modern = self.data.iter().any(|group| {
            group.group_name == presets
                && group
                    .options
                    .iter()
                    .any(|setting| matches!(setting.name.as_str(), "ResolutionScaling" | "DLSS"))
        });
        if modern {
            match self
                .setting(presets, "ResolutionScaling")
                .and_then(Setting::selection)
            {
                Some("DLSS") => quality_mode(self.setting(presets, "DLSS")),
                Some("Off" | "FSR" | "XeSS") => DlssMode::Off,
                Some(_) | None => DlssMode::Unknown,
            }
        } else {
            quality_mode(self.setting("/graphics/dynamicresolution", "DLSS"))
        }
    }

    fn statuses(&self) -> [DlssStatus; 3] {
        let presets = "/graphics/presets";
        [
            match self.mode() {
                DlssMode::Off => DlssStatus::Disabled,
                DlssMode::Dlaa => DlssStatus::Dlaa,
                DlssMode::Unknown => DlssStatus::Unknown,
                DlssMode::Auto
                | DlssMode::Quality
                | DlssMode::Balanced
                | DlssMode::Performance
                | DlssMode::UltraPerformance => DlssStatus::Enabled,
            },
            self.setting(presets, "DLSSFrameGen")
                .map_or(DlssStatus::Unknown, Setting::boolean_status),
            self.setting(presets, "DLSS_D")
                .map_or(DlssStatus::Unknown, Setting::boolean_status),
        ]
    }
}

fn quality_mode(setting: Option<&Setting>) -> DlssMode {
    match setting.and_then(Setting::selection) {
        Some("Off") => DlssMode::Off,
        Some("DLAA") => DlssMode::Dlaa,
        Some("Auto") => DlssMode::Auto,
        Some("Quality") => DlssMode::Quality,
        Some("Balanced") => DlssMode::Balanced,
        Some("Performance") => DlssMode::Performance,
        Some("Ultra Performance") => DlssMode::UltraPerformance,
        Some(_) | None => DlssMode::Unknown,
    }
}

/// Check saved Cyberpunk settings in the default Steam Proton prefix.
/// Multiple Windows users must agree; neither file presence nor defaults imply activation.
pub(super) fn read_cyberpunk(prefix: &Path, info: &mut DlssInfo) {
    let root = match prefix.canonicalize() {
        Ok(root) => root,
        Err(_) => return,
    };
    let users = match fs::read_dir(root.join("drive_c/users")) {
        Ok(users) => users,
        Err(_) => return,
    };
    let mut combined: Option<([DlssStatus; 3], DlssMode)> = None;
    for user in users {
        let user = match user {
            Ok(user) => user,
            Err(_) => return,
        };
        let path = user
            .path()
            .join("AppData/Local/CD Projekt Red/Cyberpunk 2077/UserSettings.json");
        let path = match path.canonicalize() {
            Ok(path) if path.starts_with(&root) => path,
            Ok(_) => return,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(_) => return,
        };
        // Parse only small settings files; malformed/unsupported schemas stay unknown.
        let parsed = fs::File::open(path).and_then(|file| {
            let mut bytes = Vec::new();
            file.take(2 * 1024 * 1024 + 1).read_to_end(&mut bytes)?;
            Ok(bytes)
        });
        let statuses = match parsed {
            Ok(bytes) if bytes.len() <= 2 * 1024 * 1024 => {
                match serde_json::from_slice::<Settings>(&bytes) {
                    Ok(settings) => (settings.statuses(), settings.mode()),
                    Err(_) => ([DlssStatus::Unknown; 3], DlssMode::Unknown),
                }
            }
            Ok(_) | Err(_) => ([DlssStatus::Unknown; 3], DlssMode::Unknown),
        };
        combined = Some(match combined {
            Some(previous) => (
                std::array::from_fn(|i| {
                    if previous.0[i] == statuses.0[i] {
                        previous.0[i]
                    } else {
                        DlssStatus::Unknown
                    }
                }),
                if previous.1 == statuses.1 {
                    previous.1
                } else {
                    DlssMode::Unknown
                },
            ),
            None => statuses,
        });
    }
    if let Some(([super_resolution, frame_generation, ray_reconstruction], mode)) = combined {
        info.super_resolution = super_resolution;
        info.frame_generation = frame_generation;
        info.ray_reconstruction = ray_reconstruction;
        info.mode = mode;
        info.settings_source =
            Some("Cyberpunk 2077 UserSettings.json (default Proton prefix)".to_string());
    }
}
