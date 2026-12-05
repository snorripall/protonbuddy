//! Curated compositor / tool compatibility facts.
//!
//! **v1 distribution:** facts ship as bundled JSON
//! (`app/data/compat_facts.json`, optional
//! `$XDG_DATA_HOME/protonbuddy/compat_facts.json` override). **Later:** move
//! the curated pack behind protonbuddy-api (refreshable, same schema) so the
//! desktop stops needing an app release for fact updates; keep local matching
//! and the optional on-disk cache/override path.
//!
//! Matching uses **local** host context already collected for the desktop app
//! (`SystemInfo.compositor`, GPU vendor, distro). Nothing here adds anonymous
//! telemetry fields.
//!
//! Warnings are display-only: Optimize and game-config UI surface them; Steam
//! launch strings are never rewritten from fact matches.

mod detect;
mod load;
mod matching;
mod schema;

pub use detect::{HostContext, detect_compositor};
pub use load::{bundled_fact_pack, load_fact_pack, load_fact_pack_from, override_path};
pub use matching::{collect_subjects, format_warnings_section, match_warnings};
pub use schema::{
    CompatFact, CompatWarning, Confidence, ContextKind, Evidence, EvidenceKind, FactContext,
    FactPack, MatchMode, Relation, SCHEMA_VERSION,
};

use crate::models::SystemInfo;
use std::collections::BTreeSet;

/// Convenience: match the active pack against system info + launch fragments.
pub fn warnings_for(system: &SystemInfo, fragments: &[&str]) -> Vec<CompatWarning> {
    let pack = load_fact_pack();
    let host = HostContext::from_system(system);
    let subjects = collect_subjects(fragments.iter().copied());
    match_warnings(&pack, &host, &subjects)
}

/// Match against an explicit subject set (e.g. toggle-derived tokens).
pub fn warnings_for_subjects(
    system: &SystemInfo,
    subjects: impl IntoIterator<Item = String>,
) -> Vec<CompatWarning> {
    let pack = load_fact_pack();
    let host = HostContext::from_system(system);
    let set: BTreeSet<String> = subjects.into_iter().collect();
    match_warnings(&pack, &host, &set)
}
