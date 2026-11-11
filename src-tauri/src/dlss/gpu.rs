//! GPU recommendations use the physical NVIDIA device, never GPUI's renderer.
//! NVIDIA advises the first transformer on RTX 20/30 because L/M cost more there:
//! https://www.nvidia.com/en-us/geforce/news/dlss-4-5-dynamic-multi-frame-gen-6x-2nd-gen-transformer-super-res/

use super::{DlssFeature, presentation::Generation};
use std::fs;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RtxSeries {
    Twenty,
    Thirty,
    Forty,
    Fifty,
}

#[derive(Debug, Clone)]
pub struct GpuProfile {
    pub name: String,
    pub series: Option<RtxSeries>,
}

impl GpuProfile {
    pub fn from_name(name: String) -> Self {
        let series = name
            .split_once("GeForce RTX ")
            .and_then(|(_, model)| model.split_whitespace().next())
            .and_then(|model| model.parse::<u16>().ok())
            .and_then(|model| match model / 100 {
                20 => Some(RtxSeries::Twenty),
                30 => Some(RtxSeries::Thirty),
                40 => Some(RtxSeries::Forty),
                50 => Some(RtxSeries::Fifty),
                _ => None,
            });
        Self { name, series }
    }

    pub fn supports(&self, feature: DlssFeature) -> Option<bool> {
        self.series.map(|series| match feature {
            DlssFeature::SuperResolution | DlssFeature::RayReconstruction => true,
            DlssFeature::FrameGeneration => {
                matches!(series, RtxSeries::Forty | RtxSeries::Fifty)
            }
        })
    }

    pub fn recommended(&self, feature: DlssFeature) -> Option<Generation> {
        match (self.series, feature) {
            (_, DlssFeature::RayReconstruction) => None,
            (Some(RtxSeries::Twenty | RtxSeries::Thirty), DlssFeature::SuperResolution) => {
                Some(Generation::Four)
            }
            (Some(RtxSeries::Forty | RtxSeries::Fifty), _) => Some(Generation::FourPointFive),
            (Some(RtxSeries::Twenty | RtxSeries::Thirty), DlssFeature::FrameGeneration)
            | (None, _) => None,
        }
    }

    pub fn guidance(&self, feature: DlssFeature) -> &'static str {
        match (self.series, feature) {
            (_, DlssFeature::RayReconstruction) => {
                "No GPU-specific ray-reconstruction performance recommendation is verified. Compare the available releases in your game."
            }
            (Some(RtxSeries::Twenty | RtxSeries::Thirty), DlssFeature::SuperResolution) => {
                "Recommended starting point: DLSS 4 / preset K. DLSS 4.5 L/M can cost more on this GPU. Benchmark in your game."
            }
            (Some(RtxSeries::Twenty | RtxSeries::Thirty), DlssFeature::FrameGeneration) => {
                "NVIDIA frame generation needs RTX 40 or RTX 50. Replacing the DLL does not enable it on this GPU."
            }
            (Some(RtxSeries::Forty), DlssFeature::FrameGeneration) => {
                "RTX 40 supports 2x frame generation, not multi-frame generation."
            }
            (Some(RtxSeries::Fifty), DlssFeature::FrameGeneration) => {
                "RTX 50 supports multi-frame generation when the game integrates it."
            }
            (Some(_), _) => {
                "Recommendation is based on NVIDIA's GPU guidance, not a benchmark of this game."
            }
            (None, _) => "GPU support could not be verified. No automatic recommendation.",
        }
    }
}

/// Read only the model name. Multiple NVIDIA devices need an explicit device choice.
pub fn detect() -> GpuProfile {
    let names = fs::read_dir("/proc/driver/nvidia/gpus")
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter_map(|entry| fs::read_to_string(entry.path().join("information")).ok())
        .filter_map(|text| {
            text.lines()
                .find_map(|line| line.strip_prefix("Model:").map(str::trim))
                .map(str::to_owned)
        })
        .collect::<Vec<_>>();
    match names.as_slice() {
        [name] => GpuProfile::from_name(name.clone()),
        [] => GpuProfile::from_name("GPU not identified".to_owned()),
        _ => GpuProfile::from_name("Multiple NVIDIA GPUs detected".to_owned()),
    }
}
