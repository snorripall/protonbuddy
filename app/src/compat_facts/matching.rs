//! Match curated facts against local host context and launch subjects.
use super::detect::HostContext;
use super::schema::{
    CompatFact, CompatWarning, ContextKind, FactPack, MatchMode, Relation,
};
use crate::params::launch_options::{LaunchText, TokenKind};
use std::collections::BTreeSet;

/// Collect subject tokens from launch option fragments (wrappers, env keys, args).
///
/// Assignments contribute both `KEY=value` and the bare `KEY` when the value is
/// truthy (`1`/`true`/`yes`/`on`). Falsy assignments such as `PROTON_ENABLE_WAYLAND=0`
/// only contribute the full `key=value` subject so curated facts can require `=1`.
pub fn collect_subjects<'a>(fragments: impl IntoIterator<Item = &'a str>) -> BTreeSet<String> {
    let mut subjects = BTreeSet::new();
    for fragment in fragments {
        let parsed = LaunchText::parse(fragment);
        for token in parsed.tokens() {
            match &token.kind {
                TokenKind::Command => {}
                TokenKind::Wrapper(name) => {
                    subjects.insert(normalize_subject(name));
                }
                TokenKind::Assignment { key, value } => {
                    let key_n = normalize_subject(key);
                    let value_n = normalize_assignment_value(value);
                    subjects.insert(format!("{key_n}={value_n}"));
                    if is_truthy_env_value(&value_n) {
                        subjects.insert(key_n);
                    }
                }
                TokenKind::Argument(arg) => {
                    let trimmed = arg.trim_start_matches('-');
                    if !trimmed.is_empty() && !trimmed.contains('/') {
                        subjects.insert(normalize_subject(trimmed));
                    }
                }
            }
        }
        // Loose contains for multi-word subjects that are not tokens.
        let lower = fragment.to_ascii_lowercase();
        for needle in ["steamlink", "steam link", "remote play", "xwayland-satellite"] {
            if lower.contains(needle) {
                subjects.insert(normalize_subject(needle));
            }
        }
    }
    subjects
}

fn normalize_subject(value: &str) -> String {
    value
        .trim()
        .to_ascii_lowercase()
        .replace(' ', "-")
}

fn normalize_assignment_value(value: &str) -> String {
    normalize_subject(
        value
            .trim()
            .trim_matches(|c| c == '\'' || c == '"'),
    )
}

fn is_truthy_env_value(value: &str) -> bool {
    matches!(value, "1" | "true" | "yes" | "on")
}

fn one_context_matches(ctx: &super::schema::FactContext, host: &HostContext) -> bool {
    let expected = ctx.id.to_ascii_lowercase();
    let actual = match ctx.kind {
        ContextKind::Compositor => host.compositor.as_deref(),
        ContextKind::Desktop => host.desktop.as_deref(),
        ContextKind::Gpu => host.gpu.as_deref(),
        ContextKind::Distro => host.distro.as_deref(),
    };
    actual.is_some_and(|value| value.eq_ignore_ascii_case(&expected))
}

fn context_matches(fact: &CompatFact, host: &HostContext) -> bool {
    one_context_matches(&fact.context, host) && fact.also.iter().all(|ctx| one_context_matches(ctx, host))
}

fn subject_matches(fact: &CompatFact, subjects: &BTreeSet<String>) -> bool {
    let subject = normalize_subject(&fact.subject);
    if subjects.contains(&subject) {
        return true;
    }
    // KEY=value facts require an exact assignment subject (no bare-key fallback).
    if subject.contains('=') {
        return false;
    }
    // Aliases: steamlink ↔ steam-link; gamemode ↔ gamemoderun.
    match subject.as_str() {
        "steamlink" | "steam-link" => {
            subjects.contains("steamlink") || subjects.contains("steam-link")
        }
        "gamemoderun" | "gamemode" => {
            subjects.contains("gamemoderun") || subjects.contains("gamemode")
        }
        "x11" => subjects.contains("x11") || subjects.contains("xwayland"),
        _ => false,
    }
}

/// Return matching warnings. Never mutates launch strings.
pub fn match_warnings(
    pack: &FactPack,
    host: &HostContext,
    subjects: &BTreeSet<String>,
) -> Vec<CompatWarning> {
    let mut out = Vec::new();
    for fact in &pack.facts {
        if !context_matches(fact, host) {
            continue;
        }
        let include = match fact.match_mode {
            MatchMode::Context => true,
            MatchMode::Subject => subject_matches(fact, subjects),
        };
        if include {
            out.push(CompatWarning::from_fact(fact));
        }
    }
    out.sort_by(|a, b| {
        relation_rank(a.relation)
            .cmp(&relation_rank(b.relation))
            .then_with(|| a.fact_id.cmp(&b.fact_id))
    });
    out
}

fn relation_rank(relation: Relation) -> u8 {
    match relation {
        Relation::Incompatible => 0,
        Relation::Requires => 1,
        Relation::Degraded => 2,
        Relation::Preferred => 3,
    }
}

/// Format a human section for Optimize / CLI output.
pub fn format_warnings_section(warnings: &[CompatWarning]) -> String {
    if warnings.is_empty() {
        return String::new();
    }
    let mut text = String::from("\n\n--- Compat Notes ---\n");
    for warning in warnings {
        text.push_str(&warning.display_line());
        text.push('\n');
        if let Some(url) = &warning.evidence_url {
            text.push_str("  source: ");
            text.push_str(url);
            text.push('\n');
        }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compat_facts::load::bundled_fact_pack;

    fn niri_host() -> HostContext {
        HostContext {
            compositor: Some("niri".into()),
            desktop: Some("niri".into()),
            gpu: Some("amd".into()),
            distro: Some("arch".into()),
        }
    }

    #[test]
    fn context_facts_surface_on_niri_without_subjects() {
        let pack = bundled_fact_pack().unwrap();
        let warnings = match_warnings(&pack, &niri_host(), &BTreeSet::new());
        let ids: Vec<_> = warnings.iter().map(|w| w.fact_id.as_str()).collect();
        assert!(ids.contains(&"niri-requires-xwayland-satellite"));
        assert!(ids.contains(&"niri-steam-needs-x11-bridge"));
        assert!(ids.contains(&"niri-steamlink-x11-capture"));
        assert!(ids.contains(&"niri-fullscreen-games-gamescope"));
        assert!(!ids.contains(&"niri-gamemoderun-session"));
    }

    #[test]
    fn gamemoderun_subject_fact_requires_token() {
        let pack = bundled_fact_pack().unwrap();
        let subjects = collect_subjects(["gamemoderun %command%"]);
        let warnings = match_warnings(&pack, &niri_host(), &subjects);
        assert!(
            warnings
                .iter()
                .any(|w| w.fact_id == "niri-gamemoderun-session")
        );
    }

    #[test]
    fn proton_wayland_subject_flags_remote_play_incompatibility() {
        let pack = bundled_fact_pack().unwrap();
        let subjects = collect_subjects(["PROTON_ENABLE_WAYLAND=1 %command%"]);
        let warnings = match_warnings(&pack, &niri_host(), &subjects);
        let hit = warnings
            .iter()
            .find(|w| w.fact_id == "niri-proton-wayland-remote-play")
            .expect("wayland proton fact");
        assert_eq!(hit.relation, Relation::Incompatible);
    }

    #[test]
    fn proton_wayland_disabled_is_not_flagged() {
        let pack = bundled_fact_pack().unwrap();
        let subjects = collect_subjects(["PROTON_ENABLE_WAYLAND=0 %command%"]);
        assert!(subjects.contains("proton_enable_wayland=0"));
        assert!(!subjects.contains("proton_enable_wayland"));
        let warnings = match_warnings(&pack, &niri_host(), &subjects);
        assert!(
            warnings
                .iter()
                .all(|w| w.fact_id != "niri-proton-wayland-remote-play")
        );
    }

    #[test]
    fn nvidia_gpu_context_matches_xwayland_perf_note() {
        let pack = bundled_fact_pack().unwrap();
        let host = HostContext {
            compositor: Some("niri".into()),
            desktop: Some("niri".into()),
            gpu: Some("nvidia".into()),
            distro: Some("arch".into()),
        };
        let warnings = match_warnings(&pack, &host, &BTreeSet::new());
        assert!(
            warnings
                .iter()
                .any(|w| w.fact_id == "niri-nvidia-xwayland-perf")
        );
    }

    #[test]
    fn unmatched_compositor_yields_no_niri_facts() {
        let pack = bundled_fact_pack().unwrap();
        let host = HostContext {
            compositor: Some("sway".into()),
            desktop: Some("sway".into()),
            gpu: Some("amd".into()),
            distro: Some("arch".into()),
        };
        let warnings = match_warnings(&pack, &host, &BTreeSet::new());
        assert!(warnings.iter().all(|w| !w.fact_id.starts_with("niri-")));
    }
}
