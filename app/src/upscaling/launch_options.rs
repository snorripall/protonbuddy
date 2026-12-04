//! Narrow, account-owned Wine rules. Full configuration bytes are transient:
//! they never enter a snapshot, public response, or serialized rule delta.
//! The transaction engine owns quiescence, durable intent, and final completion.

use super::paths;
use super::paths::{AnchoredEntry, AnchoredRoot, LockSet, PublicationReceipt, StagedEntry};
use super::types::{
    AbsolutePathBytes, EntrySnapshot, FilesystemIdentity, InstallationIdentity, LoaderName,
    RelativePathBytes, Sha256Digest, TransactionResource, UpscalingError, WineLoadOrder,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

type Result<T> = std::result::Result<T, LaunchError>;
const MAX_LAUNCH_BYTES: usize = 65536;
const MAX_CONFIG_BYTES: usize = 16 * 1024 * 1024;

/// Unsupported input is an actionable configuration outcome, not guessed text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigurationReason {
    AccountSelection,
    MissingApp,
    VdfSyntax,
    DuplicateKey,
    LaunchGrammar,
    WineGrammar,
}

#[derive(Debug)]
pub enum LaunchError {
    NeedsConfiguration(ConfigurationReason),
    Safety(UpscalingError),
}

impl LaunchError {
    /// Guidance contains no supplied launch text or profile contents.
    pub const fn guidance(&self) -> &'static str {
        match self {
            Self::NeedsConfiguration(ConfigurationReason::AccountSelection) => {
                "Select the Steam account containing this app explicitly."
            }
            Self::NeedsConfiguration(ConfigurationReason::MissingApp) => {
                "Open this app in the selected Steam account before configuring its Wine rule."
            }
            Self::NeedsConfiguration(
                ConfigurationReason::VdfSyntax | ConfigurationReason::DuplicateKey,
            ) => "Resolve malformed or duplicate selected configuration keys in Steam.",
            Self::NeedsConfiguration(ConfigurationReason::LaunchGrammar) => {
                "Use unique NAME=value assignments, simple wrappers, exactly one lowercase %command%, and literal suffix arguments; remove shell controls and substitutions."
            }
            Self::NeedsConfiguration(ConfigurationReason::WineGrammar) => {
                "Use one WINEDLLOVERRIDES assignment with unique individual DLL rules and n,b, b,n, n, b, or empty load orders."
            }
            Self::Safety(_) => {
                "Reinspect the selected configuration and reconcile external changes."
            }
        }
    }

    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::NeedsConfiguration(_) => 2,
            Self::Safety(error) => error.exit_code(),
        }
    }
}

impl std::fmt::Display for LaunchError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.guidance())
    }
}
impl std::error::Error for LaunchError {}
impl From<UpscalingError> for LaunchError {
    fn from(error: UpscalingError) -> Self {
        Self::Safety(error)
    }
}
impl From<std::io::Error> for LaunchError {
    fn from(error: std::io::Error) -> Self {
        Self::Safety(UpscalingError::Io(error))
    }
}
fn needs(reason: ConfigurationReason) -> LaunchError {
    LaunchError::NeedsConfiguration(reason)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldPresence {
    Absent,
    Empty,
    Present,
}

/// Only owned state is durable. `before_value` is one loader's load order,
/// never the assignment, wrappers, arguments, or complete launch field.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuleDelta {
    loader: LoaderName,
    before: Option<WineLoadOrder>,
    after: WineLoadOrder,
    before_value: Option<String>,
    assignment_before: Option<FieldPresence>,
    launch_before: FieldPresence,
    introduced_quotes: bool,
}

impl RuleDelta {
    pub fn loader(&self) -> &LoaderName {
        &self.loader
    }
    pub const fn before(&self) -> Option<WineLoadOrder> {
        self.before
    }
    pub const fn after(&self) -> WineLoadOrder {
        self.after
    }
}

fn order_text(order: WineLoadOrder) -> &'static str {
    match order {
        WineLoadOrder::NativeThenBuiltin => "n,b",
        WineLoadOrder::BuiltinThenNative => "b,n",
        WineLoadOrder::NativeOnly => "n",
        WineLoadOrder::BuiltinOnly => "b",
        WineLoadOrder::Disabled => "",
    }
}

fn order(value: &str) -> Result<WineLoadOrder> {
    match value {
        "n,b" => Ok(WineLoadOrder::NativeThenBuiltin),
        "b,n" => Ok(WineLoadOrder::BuiltinThenNative),
        "n" => Ok(WineLoadOrder::NativeOnly),
        "b" => Ok(WineLoadOrder::BuiltinOnly),
        "" => Ok(WineLoadOrder::Disabled),
        _ => Err(needs(ConfigurationReason::WineGrammar)),
    }
}

struct Edit {
    span: Range<usize>,
    replacement: String,
}
fn edited(input: &str, edits: &[Edit]) -> String {
    let mut output = input.to_owned();
    for edit in edits.iter().rev() {
        output.replace_range(edit.span.clone(), &edit.replacement);
    }
    output
}

struct Assignment {
    word: Range<usize>,
    value: Range<usize>,
    quoted: bool,
}
struct Launch {
    wine: Option<Assignment>,
}

/// Fresh account selection. Paths and identities are private mutation authority.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectedConfig {
    path: AbsolutePathBytes,
    identity: FilesystemIdentity,
    parent: FilesystemIdentity,
    steam_user: String,
    app_id: u32,
    steam: InstallationIdentity,
}

/// Supplementary owned-field absence metadata stays with the rule resource.
/// The frozen shared resource cannot encode assignment/field absence itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnedRuleRecord {
    pub resource: TransactionResource,
    pub delta: RuleDelta,
    pub parent: FilesystemIdentity,
}

/// This identifies transient private bytes, not an archival file snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TransientConfig {
    pub path: AbsolutePathBytes,
    pub identity: FilesystemIdentity,
    pub sha256: Sha256Digest,
    operation: Sha256Digest,
    index: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RuleState {
    Before,
    Installed,
    Conflict,
}

/// Anchored selected parent. Blocking methods are called by background work.
pub struct ConfigSession {
    root: AnchoredRoot,
    name: RelativePathBytes,
    selected: SelectedConfig,
}

use grammar::launch;
use rules::{merge, restore};
use selection::{absolute, regular, relative};
use vdf::{edit_field, launch_field};

pub use explicit::{LaunchEdit, LaunchRevision, PreparedLaunch, read_launch};
pub use prepared::PreparedRule;
pub use rules::owned_rule;
pub use selection::select_config;

mod cleanup;
mod explicit;
mod grammar;
mod prepared;
mod rules;
mod selection;
mod session;
mod staging;
mod vdf;

struct Token {
    span: Range<usize>,
    text: String,
    /// Decoded byte boundaries -> original file byte boundaries.
    offsets: Vec<usize>,
}

struct LaunchField {
    token: Option<Token>,
    key_start: usize,
    app_close: usize,
}
