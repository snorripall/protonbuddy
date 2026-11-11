use super::{
    ContextField as F, ContextIssue, Difference as D, METHOD, RunMetrics, metrics::verified,
};
use crate::benchmark::types::*;

fn known(value: &Option<String>) -> Option<&str> {
    value.as_deref().filter(|text| !text.trim().is_empty())
}
fn runtime(value: &RuntimeObservation) -> Option<&str> {
    match value {
        RuntimeObservation::Unknown => None,
        RuntimeObservation::Observed { value, source } => {
            (!value.trim().is_empty() && !source.trim().is_empty()).then_some(value.as_str())
        }
    }
}

pub(super) fn issues(a: &RunMetrics, b: &RunMetrics, component: Option<&str>) -> Vec<ContextIssue> {
    let mut issues = Vec::new();
    let mut record = |field, difference| {
        issues.push(ContextIssue {
            baseline: a.run.run_id.clone(),
            candidate: b.run.run_id.clone(),
            field,
            difference,
        })
    };
    let ao = &a.context.observed;
    let bo = &b.context.observed;
    let ad = &a.context.declared;
    let bd = &b.context.declared;
    for (field, left, right) in [
        (
            F::Installation,
            known(&ao.installation_id),
            known(&bo.installation_id),
        ),
        (F::Game, known(&ao.game_id), known(&bo.game_id)),
        (F::Build, known(&ao.build_id), known(&bo.build_id)),
        (
            F::ProtonTool,
            known(&ao.proton_tool),
            known(&bo.proton_tool),
        ),
        (
            F::ExecutionGpu,
            known(&ao.execution_gpu),
            known(&bo.execution_gpu),
        ),
        (F::Driver, known(&ao.driver), known(&bo.driver)),
        (F::Kernel, known(&ao.kernel), known(&bo.kernel)),
        (
            F::GraphicsApi,
            known(&ao.graphics_api),
            known(&bo.graphics_api),
        ),
        (
            F::UpscalerRuntime,
            runtime(&ao.upscaler_runtime),
            runtime(&bo.upscaler_runtime),
        ),
        (
            F::FrameGenerationRuntime,
            runtime(&ao.frame_generation_runtime),
            runtime(&bo.frame_generation_runtime),
        ),
        (F::Graphics, known(&ad.graphics), known(&bd.graphics)),
        (
            F::Scenario,
            Some(a.run.scenario.as_str()).filter(|s| !s.trim().is_empty()),
            Some(b.run.scenario.as_str()).filter(|s| !s.trim().is_empty()),
        ),
        (F::Protocol, known(&a.run.protocol), known(&b.run.protocol)),
        (
            F::Method,
            known(&a.run.metric_method),
            known(&b.run.metric_method),
        ),
    ] {
        match (left, right) {
            (Some(left), Some(right)) if left != right => record(field, D::Different),
            (Some(_), Some(_)) => {}
            (None, _) | (_, None) => record(field, D::Unknown),
        }
    }
    if [a, b]
        .iter()
        .any(|r| known(&r.run.metric_method).is_some_and(|s| s != METHOD))
    {
        record(F::Method, D::Unsupported);
    }
    if [ao, bo]
        .iter()
        .any(|o| known(&o.source).is_none() || o.observed_at_unix_ms.is_none())
    {
        record(F::ObservationProvenance, D::Unknown);
    }
    match (&ad.resolution, &bd.resolution) {
        (Some(left), Some(right))
            if left.width > 0 && left.height > 0 && right.width > 0 && right.height > 0 =>
        {
            if left != right {
                record(F::Resolution, D::Different);
            }
        }
        (Some(_), Some(_)) | (None, _) | (_, None) => record(F::Resolution, D::Unknown),
    }
    if !verified(&a.capture.source.sampling) || !verified(&b.capture.source.sampling) {
        record(F::Sampling, D::Unknown);
    }
    if a.capture.source.sampling.mode() != b.capture.source.sampling.mode() {
        record(F::Sampling, D::Different);
    }
    for (field, changed) in [
        (
            F::Installation,
            a.game.installation_id != b.game.installation_id,
        ),
        (F::Game, a.game.app_id != b.game.app_id),
        (
            F::Normalization,
            a.capture.normalization_method != b.capture.normalization_method,
        ),
        (
            F::Parser,
            a.capture.parser_version != b.capture.parser_version,
        ),
        (
            F::ReportedMemory,
            ad.reported_memory_mib != bd.reported_memory_mib,
        ),
        (
            F::LaunchSettings,
            ad.recognized_launch_settings != bd.recognized_launch_settings,
        ),
        (
            F::UnknownLaunch,
            ad.unknown_launch_sha256 != bd.unknown_launch_sha256
                || ad.unknown_launch_redacted != bd.unknown_launch_redacted,
        ),
        (F::DeclaredTool, ad.proton_tool != bd.proton_tool),
        (F::Prefixes, ad.prefixes != bd.prefixes),
        (F::Window, a.run.window != b.run.window),
    ] {
        if changed {
            record(field, D::Different);
        }
    }
    if ad
        .upscalers
        .iter()
        .filter(|u| component != Some(u.component.as_str()))
        .ne(bd
            .upscalers
            .iter()
            .filter(|u| component != Some(u.component.as_str())))
    {
        record(F::Upscalers, D::Different);
    }
    issues
}
