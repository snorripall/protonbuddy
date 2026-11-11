use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssFeature {
    SuperResolution,
    FrameGeneration,
    RayReconstruction,
}

impl DlssFeature {
    pub const ALL: [Self; 3] = [
        Self::SuperResolution,
        Self::FrameGeneration,
        Self::RayReconstruction,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::SuperResolution => "Super Resolution",
            Self::FrameGeneration => "Frame Generation",
            Self::RayReconstruction => "Ray Reconstruction",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssStatus {
    Enabled,
    Disabled,
    Dlaa,
    #[default]
    Unknown,
}

impl DlssStatus {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Enabled => "Enabled in settings",
            Self::Disabled => "Disabled in settings",
            Self::Dlaa => "DLAA in settings (no upscaling)",
            Self::Unknown => "Setting unknown",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssScanStatus {
    Complete,
    Partial,
    #[default]
    Unavailable,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DlssMode {
    Auto,
    Quality,
    Balanced,
    Performance,
    UltraPerformance,
    Dlaa,
    Off,
    #[default]
    Unknown,
}

impl DlssMode {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Quality => "Quality",
            Self::Balanced => "Balanced",
            Self::Performance => "Performance",
            Self::UltraPerformance => "Ultra Performance",
            Self::Dlaa => "DLAA",
            Self::Off => "Off",
            Self::Unknown => "Unknown",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DlssLibrary {
    pub feature: DlssFeature,
    /// Path relative to the game's installation directory.
    pub path: String,
    /// DLL FileVersion, not a DLSS marketing generation or driver override.
    pub version: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DlssInfo {
    pub scan: DlssScanStatus,
    pub libraries: Vec<DlssLibrary>,
    pub super_resolution: DlssStatus,
    pub frame_generation: DlssStatus,
    pub ray_reconstruction: DlssStatus,
    /// Saved quality selection; not a model preset or a runtime observation.
    #[serde(default)]
    pub mode: DlssMode,
    /// Recognized settings file relative to the Proton prefix.
    pub settings_source: Option<String>,
}

impl DlssInfo {
    pub const fn status(&self, feature: DlssFeature) -> DlssStatus {
        match feature {
            DlssFeature::SuperResolution => self.super_resolution,
            DlssFeature::FrameGeneration => self.frame_generation,
            DlssFeature::RayReconstruction => self.ray_reconstruction,
        }
    }

    pub fn availability(&self, feature: DlssFeature) -> String {
        let mut versions = self
            .libraries
            .iter()
            .filter(|library| library.feature == feature)
            .map(|library| library.version.as_deref().unwrap_or("version unknown"))
            .collect::<Vec<_>>();
        versions.sort_unstable();
        versions.dedup();
        if versions.is_empty() {
            match self.scan {
                DlssScanStatus::Complete => "Not found".to_string(),
                DlssScanStatus::Partial | DlssScanStatus::Unavailable => {
                    "Unknown (scan incomplete)".to_string()
                }
            }
        } else {
            format!("DLL {}", versions.join(", "))
        }
    }

    pub fn summary(&self) -> String {
        if self.libraries.is_empty() {
            match self.scan {
                DlssScanStatus::Complete => "DLSS: not found".to_string(),
                DlssScanStatus::Partial | DlssScanStatus::Unavailable => {
                    "DLSS: scan incomplete".to_string()
                }
            }
        } else if let Some(feature) = DlssFeature::ALL.into_iter().find(|feature| {
            self.libraries
                .iter()
                .any(|library| library.feature == *feature)
        }) {
            format!(
                "DLSS {}: {}; {}",
                feature.label(),
                self.availability(feature),
                self.status(feature).label()
            )
        } else {
            "DLSS: scan incomplete".to_string()
        }
    }
}
