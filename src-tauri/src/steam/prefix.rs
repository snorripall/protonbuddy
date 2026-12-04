//! Inspection paths and declared runtime paths are separate, fresh observations.
mod resolve;
pub(crate) use resolve::declared_prefix;
mod tools;
mod vdf;
use super::context::{AccountId, LibraryId, SteamContext};
use serde::Serialize;
use std::path::PathBuf;

/// Resolve the CompatToolMapping Proton tool for a Steam / non-Steam app id.
pub fn selected_tool_for_app(context: &SteamContext, app_id: &str) -> SelectedTool {
    tools::selected_tool(context, app_id)
}

pub struct PrefixRequest<'a> {
    pub library: &'a LibraryId,
    pub app_id: &'a str,
    pub account: Option<&'a AccountId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PrefixSource {
    LocalInspection,
    SteamCompatData,
    LibraryDefault,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PrefixAvailability {
    Available,
    Missing,
    Denied,
    WrongKind,
    InvalidPath,
    Unavailable,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrefixLocation {
    pub path: PathBuf,
    pub source: PrefixSource,
    pub availability: PrefixAvailability,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum PrefixIssue {
    AccountSelectionRequired,
    AccountMetadataUnavailable,
    UnsupportedLaunch,
    AmbiguousAssignment,
    ConflictingOverrides,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum PrefixResolution {
    Located(PrefixLocation),
    Unknown(PrefixIssue),
}
impl PrefixResolution {
    pub fn available(&self) -> Option<&PrefixLocation> {
        match self {
            Self::Located(location) => match location.availability {
                PrefixAvailability::Available => Some(location),
                PrefixAvailability::Missing
                | PrefixAvailability::Denied
                | PrefixAvailability::WrongKind
                | PrefixAvailability::InvalidPath
                | PrefixAvailability::Unavailable => None,
            },
            Self::Unknown(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum ToolUnknown {
    MappingUnavailable,
    MetadataUnavailable,
    AmbiguousMetadata,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum SelectedTool {
    Selected {
        name: String,
        display_name: String,
        directory: PathBuf,
        version: Option<String>,
    },
    Unknown(ToolUnknown),
}

#[derive(Debug, Clone, Serialize)]
pub struct GamePrefixContext {
    pub inspection: PrefixResolution,
    pub declared_runtime: PrefixResolution,
    pub inspection_only_override: bool,
    pub local_runtime_conflict: bool,
    pub selected_tool: SelectedTool,
    /// Neither a directory nor a Steam mapping proves what a running process uses.
    pub runtime_observed: bool,
}
