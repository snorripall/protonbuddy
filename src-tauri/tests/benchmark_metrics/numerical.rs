use crate::fixture::*;

#[test]
fn frame_mean_and_slowest_tail_when_fixed_distributions_are_selected() {
    // Given: independent literal rational expectations, not reciprocal FPS means.
    let cases = [
        (vec![1, 4], 400.0, None, 0),
        (
            [vec![10; 198], vec![20, 40]].concat(),
            5000.0 / 51.0,
            Some(100.0 / 3.0),
            2,
        ),
        (
            [vec![10; 100], vec![20; 100]].concat(),
            200.0 / 3.0,
            Some(50.0),
            2,
        ),
        ([vec![10; 98], vec![100]].concat(), 275.0 / 3.0, None, 0),
        (
            [vec![10; 99], vec![100]].concat(),
            10000.0 / 109.0,
            Some(10.0),
            1,
        ),
        (
            [vec![10; 100], vec![100]].concat(),
            1010.0 / 11.0,
            Some(200.0 / 11.0),
            2,
        ),
    ];
    for (frames, average, low, tail) in cases {
        // When
        let result = metrics(&stored("fixed", &frames)).unwrap();
        // Then
        close(&result.average_fps, average);
        match low {
            Some(low) => close(&result.low_1pct_fps, low),
            None => assert_eq!(
                result.low_1pct_fps,
                Metric::Unavailable(Unavailable::FewerThan100Frames)
            ),
        }
        assert_eq!(result.counts.eligible_frames, frames.len());
        assert_eq!(result.counts.tail_count, tail);
    }
}

#[test]
fn half_open_windows_when_logged_endpoint_rows_are_selected() {
    // Given
    let original = stored("window", &[vec![10; 198], vec![20, 40]].concat());
    for (start, end, count, expected, tail) in [
        (0, 2_040_000_001, 200, 5000.0 / 51.0, 2),
        (10_000_000, 1_010_000_000, 100, 100.0, 1),
        (10_000_000, 1_000_000_000, 99, 100.0, 0),
        (1_000_000_000, 2_040_000_000, 100, 10000.0 / 101.0, 1),
        (1_000_000_000, 2_040_000_001, 101, 2020.0 / 21.0, 2),
        (2_040_000_000, 2_040_000_001, 1, 25.0, 0),
        (0, 1_000_000_000, 99, 100.0, 0),
    ] {
        let mut run = original.clone();
        run.run.window = Some(TimeWindow {
            start_ns: ElapsedNs(start),
            end_ns: ElapsedNs(end),
        });
        // When
        let result = metrics(&run).unwrap();
        // Then
        assert_eq!(result.counts.eligible_frames, count);
        assert_eq!(result.counts.tail_count, tail);
        close(&result.average_fps, expected);
        assert_eq!(original.capture, run.capture);
    }
}

#[test]
fn unavailable_or_refused_when_window_is_empty_equal_or_reversed() {
    // Given
    for (start, end) in [(10, 10), (20, 10), (20_000_000, 30_000_000)] {
        let mut run = stored("window", &[10]);
        run.run.window = Some(TimeWindow {
            start_ns: ElapsedNs(start),
            end_ns: ElapsedNs(end),
        });
        // When
        let result = metrics(&run);
        // Then
        if start >= end {
            assert_eq!(result, Err(CompareError::InvalidWindow));
        } else {
            assert_eq!(
                result.unwrap().average_fps,
                Metric::Unavailable(Unavailable::NoEligibleSamples)
            );
        }
    }
}

#[test]
fn signed_delta_when_baseline_is_positive_zero_or_invalid() {
    // Given
    for (baseline, candidate, change, percent) in [
        (50.0, 60.0, 10.0, Some(20.0)),
        (60.0, 50.0, -10.0, Some(-50.0 / 3.0)),
        (0.0, 60.0, 60.0, None),
        (0.0, 0.0, 0.0, None),
    ] {
        // When
        let result = signed_delta(Fps(baseline), Fps(candidate));
        // Then
        close(&result.absolute_fps, change);
        match percent {
            Some(percent) => close(&result.relative_percent, percent),
            None => assert_eq!(
                result.relative_percent,
                Metric::Unavailable(Unavailable::ZeroBaseline)
            ),
        }
    }
    for invalid in [-50.0, f64::NAN, f64::INFINITY] {
        // When / Then
        assert_eq!(
            signed_delta(Fps(invalid), Fps(60.0)).absolute_fps,
            Metric::Unavailable(Unavailable::InvalidInput)
        );
        assert_eq!(
            signed_delta(Fps(50.0), Fps(invalid)).relative_percent,
            Metric::Unavailable(Unavailable::InvalidInput)
        );
    }
}

#[test]
fn finite_mean_without_overflow_when_large_finite_durations_are_present() {
    // Given
    let mut run = stored("large", &[1, 1]);
    for row in samples(&mut run) {
        row.frametime_ms = Some(FrameTimeMs(f64::MAX));
    }
    // When
    let result = metrics(&run).unwrap();
    // Then
    assert_eq!(result.mean_frametime_ms.value(), Some(f64::MAX));
    assert!(result.average_fps.value().unwrap() > 0.0);
    assert!(serde_json::to_string(&result).is_ok());
}

#[test]
fn arithmetic_unavailable_when_finite_input_has_unrepresentable_inverse_or_percent() {
    // Given
    let mut run = stored("tiny", &[1]);
    samples(&mut run)[0].frametime_ms = Some(FrameTimeMs(f64::from_bits(1)));
    // When
    let result = metrics(&run).unwrap();
    // Then
    assert_eq!(
        result.average_fps,
        Metric::Unavailable(Unavailable::ArithmeticRange)
    );
    assert_eq!(
        signed_delta(Fps(f64::from_bits(1)), Fps(f64::MAX)).relative_percent,
        Metric::Unavailable(Unavailable::ArithmeticRange)
    );
}
