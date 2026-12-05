use super::*;
use crate::models::SystemInfo;

mod boundaries;

fn system(vendor: Option<&str>, gamemode: bool, mangohud: bool) -> SystemInfo {
    SystemInfo {
        has_gamemode: gamemode,
        has_mangohud: mangohud,
        cpu_brand: "fixed fixture".into(),
        ram_total_bytes: 0,
        distro: "arch".into(),
        kernel_version: "fixture".into(),
        gpu: None,
        gpu_vendor: vendor.map(str::to_owned),
        gpu_driver: None,
        gpu_driver_version: None,
        compositor: None,
    }
}

#[test]
fn metadata_alone_never_warrants_runtime_overrides() {
    // Given
    for vendor in [Some("nvidia"), Some("amd"), Some("intel"), None] {
        let info = system(vendor, false, true);
        for runtime in [
            RuntimeEvidence::Unknown,
            RuntimeEvidence::Identified {
                tool: "Proton".into(),
                version: "10.0".into(),
            },
            RuntimeEvidence::Identified {
                tool: "unsupported-custom-runtime".into(),
                version: "0.0".into(),
            },
        ] {
            let context = PolicyContext {
                system: &info,
                runtime,
            };
            // When
            let report = recommend("%command%", &context);
            // Then
            assert!(report.proposals.is_empty(), "{vendor:?}: {report:?}");
            assert_eq!(report.evidence.runtime, context.runtime);
            assert_eq!(report.evidence.gpu_vendor.as_deref(), vendor);
        }
    }
}

#[test]
fn gamemode_is_optional_only_when_detected() {
    // Given
    for vendor in [Some("nvidia"), Some("amd"), Some("intel"), None] {
        for available in [false, true] {
            let info = system(vendor, available, true);
            let context = PolicyContext {
                system: &info,
                runtime: RuntimeEvidence::Unknown,
            };
            // When
            let report = recommend("%command%", &context);
            // Then
            assert_eq!(report.proposals.len(), usize::from(available));
            if available {
                let proposal = &report.proposals[0];
                assert_eq!(proposal.launch_fragment(), "gamemoderun");
                assert_eq!(proposal.reason, Reason::OptionalGameMode);
                assert_eq!(proposal.source, Source::GameModeReadme);
                assert_eq!(proposal.applicability, Applicability::Available);
                assert!(proposal.optional);
            }
            assert!(report.selected.is_empty());
        }
    }
}

#[test]
fn selected_legacy_custom_and_inapplicable_text_survives() {
    // Given
    let input = concat!(
        "\tCUSTOM='two words' DXVK_ASYNC=0 PROTON_NO_ESYNC=1 ",
        "PROTON_ENABLE_NVAPI='1' RADV_PERFTEST=all __GL_SHADER_DISK_CACHE=1 ",
        "MANGOHUD_LOG_FILE='/tmp/log' custom\\ wrapper %command%  --tail "
    );
    let info = system(Some("intel"), false, false);
    let context = PolicyContext {
        system: &info,
        runtime: RuntimeEvidence::Unknown,
    };
    // When
    let report = recommend(input, &context);
    // Then
    assert_eq!(report.original.as_bytes(), input.as_bytes());
    assert!(report.issues.is_empty());
    assert!(report.proposals.is_empty());
    let recognized: Vec<_> = report
        .selected
        .iter()
        .filter_map(|item| item.recognized.as_ref())
        .collect();
    assert_eq!(recognized.len(), 6);
    assert_eq!(recognized[0].value.as_deref(), Some("0"));
    assert_eq!(recognized[0].reason, Reason::LegacyOption);
    assert_eq!(recognized[2].applicability, Applicability::Inapplicable);
    assert_eq!(recognized[3].applicability, Applicability::Inapplicable);
    assert_eq!(recognized[5].reason, Reason::ExplicitCaptureOnly);
    assert_eq!(report.selected[0].raw, "CUSTOM='two words'");
    assert_eq!(report.selected.last().unwrap().raw, "--tail");
}

#[test]
fn availability_is_separate_from_recognition_and_selection() {
    // Given
    let info = system(None, false, false);
    let context = PolicyContext {
        system: &info,
        runtime: RuntimeEvidence::Unknown,
    };
    // When
    let report = recommend("gamemoderun mangohud %command%", &context);
    // Then
    assert_eq!(report.selected.len(), 2);
    for selected in &report.selected {
        assert_eq!(
            selected.recognized.as_ref().unwrap().applicability,
            Applicability::Unavailable
        );
    }
    assert!(report.proposals.is_empty());
}

#[test]
fn existing_gamemode_is_not_proposed_twice() {
    // Given
    let info = system(None, true, false);
    let context = PolicyContext {
        system: &info,
        runtime: RuntimeEvidence::Unknown,
    };
    // When
    let report = recommend("'gamemoderun' %command%", &context);
    // Then
    assert!(report.proposals.is_empty());
    assert_eq!(report.selected[0].raw, "'gamemoderun'");
}

#[test]
fn exact_recognition_does_not_reinterpret_custom_or_suffix_text() {
    // Given
    let input = "DXVK_ASYNC_EXTRA=1 NOTE='DXVK_ASYNC=1' gamemoderunner %command% gamemoderun";
    let info = system(None, true, false);
    let context = PolicyContext {
        system: &info,
        runtime: RuntimeEvidence::Unknown,
    };
    // When
    let report = recommend(input, &context);
    // Then
    assert!(report.selected.iter().all(|item| item.recognized.is_none()));
    assert_eq!(report.proposals.len(), 1);
    assert_eq!(report.original, input);
}
