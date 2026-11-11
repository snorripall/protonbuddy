//! Explicit editor/capture publication. Revisions are transient, not vault resources.
use super::*;
use crate::models::{LaunchSnapshot, LaunchTarget};
use crate::params::launch_options::AssignmentEdit;
use crate::steam::context::{AccountId, DiscoveryIssue, InstallationId, SteamContext};

/// A selected installation/account/app read. No profile bytes or serialization.
pub struct LaunchRevision {
    selected: SelectedConfig,
    installation: InstallationId,
    revision: Sha256Digest,
    text: String,
}

impl LaunchRevision {
    pub fn selected(&self) -> &SelectedConfig {
        &self.selected
    }
    pub fn revision(&self) -> &Sha256Digest {
        &self.revision
    }
    pub fn text(&self) -> &str {
        &self.text
    }
}

/// Read current bytes through installation-qualified, no-follow account authority.
/// # Errors
/// Refuses missing, ambiguous, foreign or replaced installation/account authority.
pub fn read_launch(
    context: &SteamContext,
    app_id: u32,
    account: Option<&AccountId>,
) -> Result<LaunchRevision> {
    let fresh = context.refresh().map_err(|_| UpscalingError::StalePlan)?;
    if fresh.issues.contains(&DiscoveryIssue::AccountsUnavailable) {
        return Err(needs(ConfigurationReason::AccountSelection));
    }
    let account = fresh
        .account(account)
        .map_err(|_| UpscalingError::StalePlan)?;
    let selected = select_config(
        fresh.installation.root(),
        app_id,
        account.as_ref().map(|account| account.user_id.as_str()),
    )?;
    if !fresh
        .accounts
        .iter()
        .any(|account| account.user_id == selected.steam_user)
    {
        return Err(needs(ConfigurationReason::AccountSelection));
    }
    let session = ConfigSession::open(&selected)?;
    let entry = session.root.preflight(&session.name)?;
    if regular(&entry)?.0 != selected.identity {
        return Err(UpscalingError::StalePlan.into());
    }
    let field = launch_field(&entry.before().bytes, app_id)?;
    let revision = Sha256Digest::of_bytes(&entry.before().bytes);
    entry.revalidate()?;
    Ok(LaunchRevision {
        selected,
        installation: fresh.installation,
        revision,
        text: field.token.map(|token| token.text).unwrap_or_default(),
    })
}

pub enum LaunchEdit<'a> {
    Unchanged,
    Prepared(Box<PreparedLaunch<'a>>),
}

/// No owned-rule record: explicit edits never become archived profile snapshots.
pub struct PreparedLaunch<'a> {
    entry: AnchoredEntry<'a>,
    stage: StagedEntry,
    transient: TransientConfig,
}

impl PreparedLaunch<'_> {
    pub fn transient(&self) -> &TransientConfig {
        &self.transient
    }
    pub fn publish(&self, locks: &LockSet) -> Result<PublicationReceipt> {
        Ok(self.entry.publish(&self.stage, locks)?)
    }
    pub fn displaced(&self, receipt: &PublicationReceipt) -> Result<TransientConfig> {
        super::prepared::displaced(&self.entry, &self.transient, receipt)
    }
}

impl ConfigSession {
    /// Stage only selected literal assignments against a fresh full-file revision.
    /// # Errors
    /// Refuses stale/foreign reads, unsupported grammar and missing selected locks.
    /// Publication revalidates both live bytes and namespace before exchange.
    pub fn stage_launch(
        &self,
        expected: &LaunchRevision,
        edits: &[AssignmentEdit<'_>],
        operation: &Sha256Digest,
        index: usize,
        locks: &LockSet,
    ) -> Result<LaunchEdit<'_>> {
        self.require_lock(locks)?;
        if expected.selected != self.selected {
            return Err(UpscalingError::StalePlan.into());
        }
        let context = SteamContext::open(expected.installation.root())?;
        if context.installation != expected.installation
            || !context
                .accounts
                .iter()
                .any(|account| account.user_id == self.selected.steam_user)
        {
            return Err(UpscalingError::StalePlan.into());
        }
        let entry = self.root.preflight(&self.name)?;
        if regular(&entry)?.0 != self.selected.identity
            || Sha256Digest::of_bytes(&entry.before().bytes) != expected.revision
        {
            return Err(UpscalingError::StalePlan.into());
        }
        let field = launch_field(&entry.before().bytes, self.selected.app_id)?;
        let input = field.token.as_ref().map_or("", |token| token.text.as_str());
        if input != expected.text {
            return Err(UpscalingError::StalePlan.into());
        }
        let source = if input.is_empty() && !edits.is_empty() {
            "%command%"
        } else {
            input
        };
        let target = LaunchTarget::new(
            expected.installation.root(),
            &self.selected.steam_user,
            self.selected.app_id,
        )
        .map_err(|_| UpscalingError::InvalidInput)?;
        let current = LaunchSnapshot::new(&target, &entry.before().bytes, source);
        let output = current
            .rewrite(&current, edits)
            .map_err(|_| needs(ConfigurationReason::LaunchGrammar))?;
        if output == input {
            entry.revalidate()?;
            return Ok(LaunchEdit::Unchanged);
        }
        let bytes = edit_field(
            &entry.before().bytes,
            &field,
            &[Edit {
                span: 0..input.len(),
                replacement: output,
            }],
        )?;
        let (stage, transient) = self.stage_config(&entry, &bytes, operation, index, locks)?;
        Ok(LaunchEdit::Prepared(Box::new(PreparedLaunch {
            entry,
            stage,
            transient,
        })))
    }
}
