pub use protonbuddy_lib::benchmark::{compare::*, mangohud::parse_mangohud, store::*, types::*};
use std::fmt::Write;

pub fn stored(id: &str, frames: &[u32]) -> StoredRun {
    let mut text = String::from("fps,frametime,elapsed,capture\n");
    let mut elapsed = 0u64;
    for ms in frames {
        elapsed += u64::from(*ms) * 1_000_000;
        writeln!(text, ",{ms},{elapsed},{id}").unwrap();
    }
    StoredRun {
        game: GameKey {
            installation_id: "installation".into(),
            app_id: "42".into(),
        },
        run: BenchmarkRun {
            schema_version: RecordVersion::V1,
            run_id: RunId(id.into()),
            capture_id: CaptureId(format!("capture-{id}")),
            context_id: ContextId(format!("context-{id}")),
            name: id.into(),
            scenario: "scene".into(),
            protocol: Some("protocol".into()),
            replicate_group: Some("group".into()),
            window: None,
            metric_method: Some(METHOD.into()),
        },
        context: BenchmarkContext {
            schema_version: RecordVersion::V1,
            context_id: ContextId(format!("context-{id}")),
            declared: DeclaredSettings {
                resolution: Some(Resolution {
                    width: 1920,
                    height: 1080,
                }),
                graphics: Some("high".into()),
                ..Default::default()
            },
            observed: ObservedContext {
                observed_at_unix_ms: Some(1),
                source: Some("fixture receipt".into()),
                installation_id: Some("installation".into()),
                game_id: Some("42".into()),
                build_id: Some("build".into()),
                proton_tool: Some("Proton".into()),
                execution_gpu: Some("physical GPU".into()),
                driver: Some("driver".into()),
                kernel: Some("kernel".into()),
                graphics_api: Some("Vulkan".into()),
                upscaler_runtime: RuntimeObservation::Observed {
                    value: "SR".into(),
                    source: "receipt".into(),
                },
                frame_generation_runtime: RuntimeObservation::Observed {
                    value: "off".into(),
                    source: "receipt".into(),
                },
                ..Default::default()
            },
        },
        capture: parse_mangohud(
            text.as_bytes(),
            CaptureSource {
                capture_id: CaptureId(format!("capture-{id}")),
                sampling: SamplingProvenance::ObservedLogInterval {
                    milliseconds: 0,
                    source: "fixture receipt".into(),
                },
            },
        )
        .unwrap(),
    }
}

pub fn spec() -> ComparisonSpec {
    ComparisonSpec {
        scenario: "scene".into(),
        protocol: "protocol".into(),
        variant: Some(VariantChange {
            baseline_id: "before".into(),
            candidate_id: "after".into(),
            description: "explicit experiment".into(),
            upscaler_component: None,
        }),
    }
}
pub fn close(value: &Metric, expected: f64) {
    let actual = value.value().unwrap();
    assert!((actual - expected).abs() < 1e-8, "{actual} != {expected}");
}
pub fn samples(run: &mut StoredRun) -> &mut Vec<BenchmarkSample> {
    match &mut run.capture {
        MangoHudDocument::Samples(capture) => &mut capture.samples,
        MangoHudDocument::Summary(_) => panic!("samples required"),
    }
}
pub fn sampling(run: &mut StoredRun, sampling: SamplingProvenance) {
    match &mut run.capture {
        MangoHudDocument::Samples(capture) => capture.metadata.source.sampling = sampling,
        MangoHudDocument::Summary(_) => panic!("samples required"),
    }
}
