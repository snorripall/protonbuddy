//! Pure historical metrics and explicit, descriptive comparisons.
mod context;
mod metrics;
mod records;
use crate::benchmark::{store::StoredRun, types::*};
pub use metrics::metrics;
pub use records::{
    CompareError, Comparison, ComparisonSpec, ContextField, ContextIssue, Counts, Delta,
    Difference, Interpretation, Metric, ReplicateMetrics, RunMetrics, SampleStatistics,
    Unavailable, VariantChange,
};

pub const METHOD: &str = "pb-frame-tail-v1";

/// Signed descriptive difference of nonnegative finite FPS, with no percentage at zero.
pub fn signed_delta(baseline: Fps, candidate: Fps) -> Delta {
    if [baseline.0, candidate.0]
        .iter()
        .any(|n| !n.is_finite() || *n < 0.0)
    {
        return Delta {
            absolute_fps: Metric::Unavailable(Unavailable::InvalidInput),
            relative_percent: Metric::Unavailable(Unavailable::InvalidInput),
        };
    }
    let difference = candidate.0 - baseline.0;
    Delta {
        absolute_fps: metrics::finite(difference),
        relative_percent: if baseline.0 == 0.0 {
            Metric::Unavailable(Unavailable::ZeroBaseline)
        } else {
            metrics::finite((difference / baseline.0) * 100.0)
        },
    }
}

fn group(runs: &[StoredRun]) -> Result<ReplicateMetrics, CompareError> {
    if runs.is_empty() {
        return Err(CompareError::EmptyGroup);
    }
    let runs = runs.iter().map(metrics).collect::<Result<Vec<_>, _>>()?;
    let average = |low| {
        if runs.len() > 1
            && runs.iter().any(|run| {
                run.run.replicate_group.as_ref().is_none_or(|id| {
                    id.trim().is_empty() || Some(id) != runs[0].run.replicate_group.as_ref()
                })
            })
        {
            return Metric::Unavailable(Unavailable::UnmatchedReplicateGroup);
        }
        let values = runs
            .iter()
            .map(|run| {
                if low {
                    &run.low_1pct_fps
                } else {
                    &run.average_fps
                }
            })
            .map(Metric::value)
            .collect::<Option<Vec<_>>>();
        match values {
            Some(values) => metrics::mean(&values),
            None => Metric::Unavailable(Unavailable::MissingRunMetric),
        }
    };
    Ok(ReplicateMetrics {
        average_fps: average(false),
        low_1pct_fps: average(true),
        runs,
    })
}

fn delta(baseline: &Metric, candidate: &Metric) -> Delta {
    match (baseline, candidate) {
        (Metric::Available(a), Metric::Available(b)) => signed_delta(Fps(*a), Fps(*b)),
        (Metric::Unavailable(_), _) | (_, Metric::Unavailable(_)) => Delta {
            absolute_fps: Metric::Unavailable(Unavailable::MissingRunMetric),
            relative_percent: Metric::Unavailable(Unavailable::MissingRunMetric),
        },
    }
}

/// Compare explicitly selected groups with equal weights for independent runs.
/// Missing/different context remains visible even when a numerical delta exists.
/// No runtime setting or causal performance verdict is inferred.
///
/// # Errors
/// Refuses empty groups, repeated run/capture/source identities and invalid run metrics.
pub fn compare(
    baseline: &[StoredRun],
    candidate: &[StoredRun],
    spec: &ComparisonSpec,
) -> Result<Comparison, CompareError> {
    let baseline = group(baseline)?;
    let candidate = group(candidate)?;
    let mut seen: Vec<&RunMetrics> = Vec::new();
    for run in baseline.runs.iter().chain(&candidate.runs) {
        if seen.iter().any(|prior| {
            prior.run.run_id == run.run.run_id
                || prior.run.capture_id == run.run.capture_id
                || prior.capture.source_sha256 == run.capture.source_sha256
        }) {
            return Err(CompareError::DuplicateCapture {
                run_id: run.run.run_id.clone(),
            });
        }
        seen.push(run);
    }
    let mut issues = Vec::new();
    // Both groups are nonempty by construction.
    let a = &baseline.runs[0];
    let b = &candidate.runs[0];
    for group in [&baseline, &candidate] {
        let first = &group.runs[0];
        for run in &group.runs {
            let mut record = |field, difference| {
                issues.push(ContextIssue {
                    baseline: first.run.run_id.clone(),
                    candidate: run.run.run_id.clone(),
                    field,
                    difference,
                })
            };
            match (&first.run.replicate_group, &run.run.replicate_group) {
                (Some(left), Some(right))
                    if !left.trim().is_empty() && !right.trim().is_empty() =>
                {
                    if left != right {
                        record(ContextField::ReplicateGroup, Difference::Different);
                    }
                }
                (Some(_), Some(_)) | (None, _) | (_, None) => {
                    record(ContextField::ReplicateGroup, Difference::Unknown)
                }
            }
            for (field, value, expected) in [
                (
                    ContextField::Scenario,
                    Some(run.run.scenario.as_str()),
                    spec.scenario.as_str(),
                ),
                (
                    ContextField::Protocol,
                    run.run.protocol.as_deref(),
                    spec.protocol.as_str(),
                ),
            ] {
                match value {
                    Some(value) if !value.trim().is_empty() && !expected.trim().is_empty() => {
                        if value != expected {
                            record(field, Difference::Different);
                        }
                    }
                    Some(_) | None => record(field, Difference::Unknown),
                }
            }
            if run.run.run_id != first.run.run_id {
                issues.extend(context::issues(first, run, None));
            }
        }
    }
    let component = spec
        .variant
        .as_ref()
        .and_then(|v| v.upscaler_component.as_deref());
    issues.extend(context::issues(a, b, component));
    if spec.variant.as_ref().is_none_or(|v| {
        v.baseline_id.trim().is_empty()
            || v.candidate_id.trim().is_empty()
            || v.baseline_id == v.candidate_id
            || v.description.trim().is_empty()
            || v.upscaler_component
                .as_ref()
                .is_some_and(|s| s.trim().is_empty())
    }) {
        issues.push(ContextIssue {
            baseline: a.run.run_id.clone(),
            candidate: b.run.run_id.clone(),
            field: ContextField::Variant,
            difference: Difference::Unknown,
        });
    }
    Ok(Comparison {
        schema_version: RecordVersion::V1,
        method: "pb-equal-run-weight-v1".into(),
        spec: spec.clone(),
        average_delta: delta(&baseline.average_fps, &candidate.average_fps),
        low_1pct_delta: delta(&baseline.low_1pct_fps, &candidate.low_1pct_fps),
        baseline,
        candidate,
        issues,
        interpretation: Interpretation::DescriptiveOnly,
    })
}
