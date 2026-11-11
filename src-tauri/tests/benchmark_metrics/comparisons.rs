use crate::fixture::*;

#[test]
fn equal_run_weights_when_replicates_have_unequal_durations_and_sample_counts() {
    // Given
    let baseline = [
        stored("base-short", &[20; 100]),
        stored("base-long", &[10; 1000]),
    ];
    let candidate = [
        stored("after-short", &[10; 100]),
        stored("after-long", &[10; 1000]),
    ];
    let original = baseline.clone();
    // When
    let result = compare(&baseline, &candidate, &spec()).unwrap();
    // Then
    close(&result.baseline.average_fps, 75.0);
    close(&result.candidate.average_fps, 100.0);
    close(&result.average_delta.absolute_fps, 25.0);
    close(&result.average_delta.relative_percent, 100.0 / 3.0);
    close(&result.baseline.low_1pct_fps, 75.0);
    assert!(result.issues.is_empty(), "{:?}", result.issues);
    assert_eq!(result.interpretation, Interpretation::DescriptiveOnly);
    assert_eq!(baseline, original);
    let roundtrip: Comparison =
        serde_json::from_str(&serde_json::to_string(&result).unwrap()).unwrap();
    assert_eq!(roundtrip, result);
}

#[test]
fn refused_when_reimports_or_shared_capture_windows_are_counted_as_replicates() {
    // Given
    let base = stored("same", &[20; 100]);
    let mut reimport = base.clone();
    reimport.run.run_id = RunId("reimport".into());
    reimport.run.window = Some(TimeWindow {
        start_ns: ElapsedNs(1),
        end_ns: ElapsedNs(1_000_000_000),
    });
    // When / Then
    assert!(matches!(
        compare(
            &[base.clone(), reimport.clone()],
            &[stored("other", &[10; 100])],
            &spec()
        ),
        Err(CompareError::DuplicateCapture { .. })
    ));
    assert!(matches!(
        compare(&[base], &[reimport], &spec()),
        Err(CompareError::DuplicateCapture { .. })
    ));
}

#[test]
fn descriptive_limits_when_essential_context_is_missing_or_different() {
    // Given
    let base = stored("before", &[20; 100]);
    let mut candidate = stored("after", &[10; 100]);
    candidate.context.observed.execution_gpu = None;
    candidate.context.observed.ui_renderer = Some("known UI renderer".into());
    candidate.context.observed.frame_generation_runtime = RuntimeObservation::Unknown;
    candidate.context.observed.build_id = Some("different build".into());
    candidate.context.declared.resolution = None;
    candidate.run.metric_method = Some("different-method".into());
    candidate.run.protocol = None;
    candidate.run.replicate_group = None;
    // When
    let result = compare(&[base], &[candidate], &spec()).unwrap();
    // Then
    close(&result.average_delta.absolute_fps, 50.0);
    for field in [
        ContextField::ExecutionGpu,
        ContextField::FrameGenerationRuntime,
        ContextField::Build,
        ContextField::Resolution,
        ContextField::Method,
        ContextField::Protocol,
        ContextField::ReplicateGroup,
    ] {
        assert!(
            result.issues.iter().any(|issue| issue.field == field),
            "{field:?}"
        );
    }
    assert_eq!(result.interpretation, Interpretation::DescriptiveOnly);
}

#[test]
fn unavailable_group_low_when_one_run_has_too_few_frames() {
    // Given
    let baseline = [stored("short", &[20; 99]), stored("long", &[10; 1000])];
    // When
    let result = compare(&baseline, &[stored("after", &[10; 100])], &spec()).unwrap();
    // Then
    close(&result.baseline.average_fps, 75.0);
    assert_eq!(
        result.baseline.low_1pct_fps,
        Metric::Unavailable(Unavailable::MissingRunMetric)
    );
    assert_eq!(
        result.low_1pct_delta.absolute_fps,
        Metric::Unavailable(Unavailable::MissingRunMetric)
    );
}

#[test]
fn visible_nonvariant_changes_when_an_upscaler_is_the_declared_variant() {
    // Given
    let mut base = stored("before", &[20; 100]);
    let mut candidate = stored("after", &[10; 100]);
    for (run, version) in [(&mut base, "v1"), (&mut candidate, "v2")] {
        run.context.declared.upscalers = vec![UpscalerIdentity {
            component: "SR".into(),
            version: Some(version.into()),
            sha256: None,
        }];
    }
    candidate.context.declared.graphics = Some("different preset".into());
    let mut spec = spec();
    spec.variant.as_mut().unwrap().upscaler_component = Some("SR".into());
    // When
    let result = compare(&[base], &[candidate], &spec).unwrap();
    // Then
    assert!(
        result
            .issues
            .iter()
            .any(|i| i.field == ContextField::Graphics)
    );
    assert!(
        !result
            .issues
            .iter()
            .any(|i| i.field == ContextField::Upscalers)
    );
}

#[test]
fn visible_limits_when_a_later_replicate_has_changed_context_or_group() {
    // Given
    let base = stored("first", &[20; 100]);
    let mut later = stored("later", &[10; 100]);
    later.context.observed.execution_gpu = None;
    later.run.replicate_group = Some("other-group".into());
    let mut spec = spec();
    spec.variant = None;
    // When
    let result = compare(&[base, later], &[stored("after", &[10; 100])], &spec).unwrap();
    // Then
    assert_eq!(
        result.baseline.average_fps,
        Metric::Unavailable(Unavailable::UnmatchedReplicateGroup)
    );
    for field in [
        ContextField::ExecutionGpu,
        ContextField::ReplicateGroup,
        ContextField::Variant,
    ] {
        assert!(result.issues.iter().any(|i| i.field == field), "{field:?}");
    }
}
