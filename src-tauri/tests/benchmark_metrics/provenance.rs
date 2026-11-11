use crate::fixture::*;

#[test]
fn cell_statistics_only_when_sampling_is_unverified_interval_or_declared() {
    // Given
    for provenance in [
        SamplingProvenance::Unknown,
        SamplingProvenance::Declared(SamplingMode::PerFrame),
        SamplingProvenance::ObservedLogInterval {
            milliseconds: 100,
            source: "receipt".into(),
        },
        SamplingProvenance::ObservedLogInterval {
            milliseconds: 0,
            source: "".into(),
        },
    ] {
        let mut run = stored("unverified", &[vec![10; 198], vec![20, 40]].concat());
        sampling(&mut run, provenance);
        // When
        let result = metrics(&run).unwrap();
        // Then
        assert_eq!(
            result.average_fps,
            Metric::Unavailable(Unavailable::UnverifiedPerFrame)
        );
        assert_eq!(
            result.low_1pct_fps,
            Metric::Unavailable(Unavailable::UnverifiedPerFrame)
        );
        assert_eq!(result.counts.tail_count, 0);
        close(&result.sample_statistics.mean_frametime_ms, 10.2);
    }
}

#[test]
fn no_invented_frames_when_fields_are_missing_nonfinite_negative_or_zero() {
    // Given
    let mut run = stored("invalid", &[10; 8]);
    let rows = samples(&mut run);
    rows[0].frametime_ms = None;
    rows[1].frametime_ms = Some(FrameTimeMs(f64::NAN));
    rows[2].frametime_ms = Some(FrameTimeMs(f64::INFINITY));
    rows[3].frametime_ms = Some(FrameTimeMs(-1.0));
    rows[4].frametime_ms = Some(FrameTimeMs(0.0));
    rows[5].elapsed_ns = None;
    rows[6].fps = Some(Fps(0.0));
    rows[7].fps = Some(Fps(f64::NAN));
    // When
    let result = metrics(&run).unwrap();
    // Then
    assert_eq!(result.counts.eligible_frames, 2);
    assert_eq!(result.counts.excluded_frames, 6);
    assert_eq!(result.counts.selected_time_rows, 7);
    assert_eq!(result.counts.sample_fps_count, 1);
    close(&result.average_fps, 100.0);
    close(&result.sample_statistics.mean_fps, 0.0);
    close(&result.sample_statistics.mean_frametime_ms, 7.5);
}

#[test]
fn unavailable_when_all_samples_or_all_durations_are_missing() {
    // Given
    for empty in [true, false] {
        let mut run = stored("empty", &[10]);
        if empty {
            samples(&mut run).clear();
        } else {
            samples(&mut run)[0].frametime_ms = None;
        }
        // When
        let result = metrics(&run).unwrap();
        // Then
        assert_eq!(
            result.average_fps,
            Metric::Unavailable(Unavailable::NoEligibleSamples)
        );
        assert_eq!(
            result.sample_statistics.mean_frametime_ms,
            Metric::Unavailable(Unavailable::NoEligibleSamples)
        );
        assert_eq!(result.counts.eligible_frames, 0);
    }
}

#[test]
fn upstream_summary_stays_separate_when_it_contains_a_low() {
    // Given
    let mut run = stored("summary", &[10]);
    run.capture = parse_mangohud(
        b"Average FPS,Average Frame Time,1% Min FPS\n60,20,45",
        CaptureSource {
            capture_id: run.run.capture_id.clone(),
            sampling: SamplingProvenance::Unknown,
        },
    )
    .unwrap();
    // When
    let result = metrics(&run).unwrap();
    // Then
    assert_eq!(
        result.average_fps,
        Metric::Unavailable(Unavailable::SummaryOnly)
    );
    assert_eq!(
        result.low_1pct_fps,
        Metric::Unavailable(Unavailable::SummaryOnly)
    );
    assert_eq!(result.counts.input_rows, 0);
    assert_eq!(
        result.upstream_summary.unwrap().upstream_low_1pct_fps,
        Some(Fps(45.0))
    );
}

#[test]
fn refused_when_historical_bindings_are_inconsistent() {
    // Given
    let mut run = stored("binding", &[10]);
    run.run.context_id = ContextId("other".into());
    // When / Then
    assert_eq!(metrics(&run), Err(CompareError::InvalidBinding));
}
