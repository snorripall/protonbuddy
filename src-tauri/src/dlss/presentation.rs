//! Marketing families are curated from NVIDIA releases, not the DLL major number.
//! https://github.com/NVIDIA/DLSS/releases
//! https://www.nvidia.com/en-us/geforce/technologies/dlss/

use super::{DlssFeature, DlssInfo, DlssScanStatus};
use crate::upscaling::types::ComponentKind;
use crate::upscaling::{artifacts, types::UpscalingError};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Generation {
    Two,
    Three,
    ThreePointFive,
    Four,
    FourPointFive,
}

impl Generation {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Two => "DLSS 2",
            Self::Three => "DLSS 3",
            Self::ThreePointFive => "DLSS 3.5",
            Self::Four => "DLSS 4",
            Self::FourPointFive => "DLSS 4.5",
        }
    }

    pub const fn description(self, feature: DlssFeature) -> &'static str {
        match (self, feature) {
            (Self::FourPointFive, DlssFeature::SuperResolution) => {
                "Second-generation transformer (K / L / M)"
            }
            (Self::FourPointFive, DlssFeature::RayReconstruction) => {
                "Updated transformer; preset F"
            }
            (Self::FourPointFive, DlssFeature::FrameGeneration) => {
                "2x on RTX 40; up to 6x on RTX 50 with game support"
            }
            (Self::Four, DlssFeature::SuperResolution) => "First-generation transformer; preset K",
            (Self::Four, DlssFeature::FrameGeneration) => "Frame generation on RTX 40 and RTX 50",
            (Self::Four, DlssFeature::RayReconstruction) => "Transformer ray reconstruction",
            (Self::Two | Self::Three | Self::ThreePointFive, DlssFeature::SuperResolution) => {
                "Classic CNN upscaling model"
            }
            (Self::Two | Self::Three | Self::ThreePointFive, DlssFeature::FrameGeneration) => {
                "Frame generation requires RTX 40 or RTX 50"
            }
            (Self::Two | Self::Three | Self::ThreePointFive, DlssFeature::RayReconstruction) => {
                "Classic ray reconstruction model"
            }
        }
    }
}

/// Only verified upstream SDK versions are mapped. Future/custom builds stay unknown.
pub fn generation(version: &str, feature: DlssFeature) -> Option<Generation> {
    let parts = version
        .trim_start_matches('v')
        .split('.')
        .map(str::parse::<u16>)
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    let (major, minor, patch) = match parts.as_slice() {
        [major, minor, patch] | [major, minor, patch, 0] => (*major, *minor, *patch),
        _ => return None,
    };
    match (major, minor, patch) {
        (2, 2, 1) | (2, 3, 0..=3) | (2, 4, 0) => Some(Generation::Two),
        (3, 1, 0 | 10 | 13 | 30) => Some(Generation::Three),
        (3, 5, 0 | 10) | (3, 7, 0 | 10 | 20) => Some(Generation::ThreePointFive),
        (310, 1, 0) | (310, 2, 1) | (310, 3 | 4, 0) => Some(Generation::Four),
        (310, 5, 0 | 3) | (310, 6 | 7, 0) | (310, 9, 1) => Some(match feature {
            DlssFeature::SuperResolution => Generation::FourPointFive,
            DlssFeature::FrameGeneration if minor >= 6 => Generation::FourPointFive,
            DlssFeature::RayReconstruction if minor >= 9 => Generation::FourPointFive,
            DlssFeature::FrameGeneration | DlssFeature::RayReconstruction => Generation::Four,
        }),
        _ => None,
    }
}

pub const fn component(feature: DlssFeature) -> ComponentKind {
    match feature {
        DlssFeature::SuperResolution => ComponentKind::DlssSuperResolution,
        DlssFeature::FrameGeneration => ComponentKind::DlssFrameGeneration,
        DlssFeature::RayReconstruction => ComponentKind::DlssRayReconstruction,
    }
}

#[derive(Debug, Clone)]
pub struct ReleaseChoice {
    pub package_id: String,
    pub feature: DlssFeature,
    pub generation: Generation,
    pub version: String,
}

impl ReleaseChoice {
    /// A generation is installed only when every discovered copy agrees.
    pub fn is_installed(&self, info: &DlssInfo) -> bool {
        let mut libraries = info
            .libraries
            .iter()
            .filter(|library| library.feature == self.feature)
            .peekable();
        libraries.peek().is_some()
            && libraries.all(|library| {
                library
                    .version
                    .as_deref()
                    .and_then(|version| generation(version, self.feature))
                    == Some(self.generation)
            })
    }
}

/// Latest verified package per feature/generation, without inventing missing releases.
pub fn choices() -> Result<Vec<ReleaseChoice>, UpscalingError> {
    let catalog = artifacts::catalog()?;
    let mut choices = Vec::new();
    for feature in DlssFeature::ALL {
        let mut families: BTreeMap<Generation, ReleaseChoice> = BTreeMap::new();
        for package in &catalog.packages {
            let Some(version) = package
                .members
                .iter()
                .find(|member| member.component == Some(component(feature)) && member.production)
                .and_then(|member| member.file_version.as_deref())
            else {
                continue;
            };
            let Some(family) = generation(version, feature) else {
                continue;
            };
            let numeric = |version: &str| {
                version
                    .split('.')
                    .filter_map(|part| part.parse::<u16>().ok())
                    .collect::<Vec<_>>()
            };
            if families
                .get(&family)
                .is_some_and(|choice| numeric(&choice.version) >= numeric(version))
            {
                continue;
            }
            families.insert(
                family,
                ReleaseChoice {
                    package_id: package.id.clone(),
                    feature,
                    generation: family,
                    version: version.to_owned(),
                },
            );
        }
        choices.extend(families.into_values());
    }
    Ok(choices)
}

impl DlssInfo {
    pub fn generation_label(&self, feature: DlssFeature) -> String {
        let mut found = self
            .libraries
            .iter()
            .filter(|library| library.feature == feature);
        let Some(first) = found.next() else {
            return match self.scan {
                DlssScanStatus::Complete => "Not installed".to_owned(),
                DlssScanStatus::Partial | DlssScanStatus::Unavailable => {
                    "Scan incomplete".to_owned()
                }
            };
        };
        let first_generation = first
            .version
            .as_deref()
            .and_then(|v| generation(v, feature));
        if found.any(|library| {
            library
                .version
                .as_deref()
                .and_then(|v| generation(v, feature))
                != first_generation
        }) {
            return "DLSS - mixed generations".to_owned();
        }
        first_generation.map_or_else(
            || "DLSS - generation unknown".to_owned(),
            |generation| generation.label().to_owned(),
        )
    }

    pub fn overview_label(&self) -> String {
        match DlssFeature::ALL.into_iter().find(|feature| {
            self.libraries
                .iter()
                .any(|library| library.feature == *feature)
        }) {
            Some(feature) => self.generation_label(feature),
            None => match self.scan {
                DlssScanStatus::Complete => "No DLSS".to_owned(),
                DlssScanStatus::Partial | DlssScanStatus::Unavailable => {
                    "DLSS not scanned".to_owned()
                }
            },
        }
    }
}
