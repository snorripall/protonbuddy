use super::{CompareError, Counts, METHOD, Metric, RunMetrics, SampleStatistics, Unavailable};
use crate::benchmark::{MAX_SAMPLES, store::StoredRun, types::*};

pub(super) fn finite(value: f64) -> Metric {
    if value.is_finite() {
        Metric::Available(value)
    } else {
        Metric::Unavailable(Unavailable::ArithmeticRange)
    }
}

// Scaling before summation keeps finite means available even when the sum overflows.
pub(super) fn mean(values: &[f64]) -> Metric {
    let Some(max) = values.iter().copied().reduce(f64::max) else {
        return Metric::Unavailable(Unavailable::NoEligibleSamples);
    };
    if max == 0.0 {
        return Metric::Available(0.0);
    }
    let Ok(count) = u32::try_from(values.len()) else {
        return Metric::Unavailable(Unavailable::ArithmeticRange);
    };
    let result = (values.iter().map(|value| value / max).sum::<f64>() / f64::from(count)) * max;
    if result == 0.0 {
        Metric::Unavailable(Unavailable::ArithmeticRange)
    } else {
        finite(result)
    }
}

pub(super) fn verified(sampling: &SamplingProvenance) -> bool {
    match sampling {
        SamplingProvenance::ObservedLogInterval {
            milliseconds,
            source,
        } => *milliseconds == 0 && !source.trim().is_empty(),
        SamplingProvenance::Declared(_) | SamplingProvenance::Unknown => false,
    }
}

fn inverse(metric: &Metric) -> Metric {
    match metric {
        Metric::Available(value) => finite(1000.0 / value),
        Metric::Unavailable(reason) => Metric::Unavailable(*reason),
    }
}

/// Compute pb-frame-tail-v1 from a bound historical run, without I/O or mutation.
///
/// Windows are [start,end), by logged elapsed time, without interpolation.
/// Frame eligibility requires known time and strictly positive finite frametime.
/// Without a window, cell statistics also retain cells with missing timestamps.
///
/// # Errors
/// Refuses inconsistent identities, nonpositive windows and oversized sample sets.
pub fn metrics(stored: &StoredRun) -> Result<RunMetrics, CompareError> {
    let metadata = match &stored.capture {
        MangoHudDocument::Samples(capture) => &capture.metadata,
        MangoHudDocument::Summary(summary) => &summary.metadata,
    };
    if stored.run.capture_id != metadata.source.capture_id
        || stored.run.context_id != stored.context.context_id
        || stored
            .context
            .observed
            .installation_id
            .as_ref()
            .is_some_and(|id| id != &stored.game.installation_id)
        || stored
            .context
            .observed
            .game_id
            .as_ref()
            .is_some_and(|id| id != &stored.game.app_id)
        || [
            &stored.run.run_id.0,
            &stored.run.capture_id.0,
            &stored.run.context_id.0,
            &stored.game.installation_id,
            &stored.game.app_id,
            &metadata.source_sha256,
        ]
        .iter()
        .any(|value| value.trim().is_empty())
    {
        return Err(CompareError::InvalidBinding);
    }
    if stored
        .run
        .window
        .as_ref()
        .is_some_and(|w| w.start_ns >= w.end_ns)
    {
        return Err(CompareError::InvalidWindow);
    }
    let unavailable = Metric::Unavailable(Unavailable::SummaryOnly);
    let mut result = RunMetrics {
        method: METHOD.into(),
        window_method: "pb-elapsed-half-open-v1".into(),
        eligibility_method: "pb-known-time-positive-finite-ms-v1".into(),
        game: stored.game.clone(),
        run: stored.run.clone(),
        context: stored.context.clone(),
        capture: metadata.clone(),
        counts: Counts::default(),
        mean_frametime_ms: unavailable.clone(),
        average_fps: unavailable.clone(),
        low_1pct_fps: unavailable.clone(),
        sample_statistics: SampleStatistics {
            method: "pb-arithmetic-cell-means-v1".into(),
            mean_fps: unavailable.clone(),
            mean_frametime_ms: unavailable,
        },
        upstream_summary: None,
    };
    let capture = match &stored.capture {
        MangoHudDocument::Summary(summary) => {
            if [
                summary.average_fps.map(|n| n.0),
                summary.average_frametime_ms.map(|n| n.0),
                summary.upstream_low_1pct_fps.map(|n| n.0),
            ]
            .into_iter()
            .flatten()
            .any(|n| !n.is_finite() || n < 0.0)
            {
                return Err(CompareError::InvalidSummary);
            }
            result.upstream_summary = Some(summary.clone());
            return Ok(result);
        }
        MangoHudDocument::Samples(capture) => capture,
    };
    if capture.samples.len() > MAX_SAMPLES {
        return Err(CompareError::SampleLimit);
    }
    let mut frames = Vec::new();
    let mut fps_cells = Vec::new();
    let mut ms_cells = Vec::new();
    for sample in &capture.samples {
        let selected = sample.elapsed_ns.is_some_and(|time| {
            stored
                .run
                .window
                .as_ref()
                .is_none_or(|w| time >= w.start_ns && time < w.end_ns)
        });
        if selected {
            result.counts.selected_time_rows += 1;
            if let Some(FrameTimeMs(ms)) = sample.frametime_ms
                && ms.is_finite()
                && ms > 0.0
            {
                frames.push(ms);
            }
        }
        if stored.run.window.is_none() || selected {
            if let Some(Fps(fps)) = sample.fps
                && fps.is_finite()
                && fps >= 0.0
            {
                fps_cells.push(fps);
            }
            if let Some(FrameTimeMs(ms)) = sample.frametime_ms
                && ms.is_finite()
                && ms >= 0.0
            {
                ms_cells.push(ms);
            }
        }
    }
    result.counts.input_rows = capture.samples.len();
    result.counts.eligible_frames = frames.len();
    result.counts.excluded_frames = capture.samples.len() - frames.len();
    result.counts.sample_fps_count = fps_cells.len();
    result.counts.sample_frametime_count = ms_cells.len();
    result.sample_statistics.mean_fps = mean(&fps_cells);
    result.sample_statistics.mean_frametime_ms = mean(&ms_cells);
    if verified(&metadata.source.sampling) {
        result.mean_frametime_ms = mean(&frames);
        result.average_fps = inverse(&result.mean_frametime_ms);
        result.low_1pct_fps = if frames.len() < 100 {
            Metric::Unavailable(Unavailable::FewerThan100Frames)
        } else {
            frames.sort_by(|a, b| b.total_cmp(a));
            let tail_count = frames.len().div_ceil(100);
            let low = inverse(&mean(&frames[..tail_count]));
            if low.value().is_some() {
                result.counts.tail_count = tail_count;
            }
            low
        };
    } else {
        result.mean_frametime_ms = Metric::Unavailable(Unavailable::UnverifiedPerFrame);
        result.average_fps = Metric::Unavailable(Unavailable::UnverifiedPerFrame);
        result.low_1pct_fps = Metric::Unavailable(Unavailable::UnverifiedPerFrame);
    }
    Ok(result)
}
