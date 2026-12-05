use super::command::{self, CommandSnapshot, OverrideKind, RowId};
use super::*;
use gpui::ClipboardItem;
use protonbuddy_lib::params::launch_options::TokenKind;
use std::rc::Rc;

mod actions;
mod generated;
mod glyph;
mod overrides;
use glyph::{Glyph, glyph};

pub(super) struct BottomPanels {
    original: String,
    projection: String,
    snapshot_projection: String,
    pub snapshot: Rc<CommandSnapshot>,
    ready: bool,
    validation: Option<String>,
    copied: bool,
    filter: Option<OverrideKind>,
    add_kind: OverrideKind,
    key: Option<Entity<InputState>>,
    value: Option<Entity<InputState>>,
    draft_error: Option<String>,
}
impl Default for BottomPanels {
    fn default() -> Self {
        Self {
            original: "%command%".into(),
            projection: "%command%".into(),
            snapshot_projection: "%command%".into(),
            snapshot: Rc::new(CommandSnapshot::new("%command%".into())),
            ready: false,
            validation: None,
            copied: false,
            filter: None,
            add_kind: OverrideKind::Env,
            key: None,
            value: None,
            draft_error: None,
        }
    }
}
impl BottomPanels {
    pub fn retain(&mut self, original: &str, projection: String) {
        self.original = if original.trim().is_empty() {
            "%command%".into()
        } else {
            original.into()
        };
        self.snapshot_projection.clone_from(&projection);
        self.projection = projection;
        self.snapshot = Rc::new(CommandSnapshot::new(self.original.clone()));
        self.ready = true;
        self.validation = None;
        self.copied = false;
    }
    pub fn text(&self, desired: &str) -> String {
        command::reconcile(&self.original, &self.projection, desired)
    }
    pub fn refresh(&mut self, desired: &str) {
        if desired == self.snapshot_projection {
            return;
        }
        let text = self.text(desired);
        self.snapshot_projection = desired.to_owned();
        if text != self.snapshot.text() {
            self.snapshot = Rc::new(CommandSnapshot::new(text));
            self.validation = None;
            self.copied = false;
        }
    }
}

impl GameEditView {
    fn bottom_available(&self, cx: &gpui::App) -> bool {
        self.bottom.ready
            && !self.loading
            && !self.saving
            && !self.optimizing
            && self.pending_conflict.is_none()
            && !self.dlss_panel.read(cx).is_busy()
            && self.bottom.snapshot.editable()
    }
    fn current_snapshot(&self, expected: &Rc<CommandSnapshot>) -> bool {
        Rc::ptr_eq(expected, &self.bottom.snapshot)
            && expected.text() == self.composed_launch_options()
    }
    pub(super) fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.bottom.key.is_some() {
            return;
        }
        let key = cx.new(|cx| {
            InputState::new(window, cx).placeholder("KEY or command (e.g. QA_NOTE, mangohud)")
        });
        let value = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Literal value / parameters; quote whitespace")
        });
        for input in [&key, &value] {
            self._subscriptions.push(cx.subscribe_in(
                input,
                window,
                |this, _, event, window, cx| match event {
                    InputEvent::PressEnter { .. } => this.add_override(window, cx),
                    InputEvent::Change => {
                        if this.bottom.draft_error.take().is_some() {
                            cx.notify();
                        }
                    }
                    _ => {}
                },
            ));
        }
        self.bottom.key = Some(key);
        self.bottom.value = Some(value);
    }
    fn manual_rows(&self) -> Vec<(RowId, String, String)> {
        let mut rows = Vec::new();
        for (index, env) in self.custom_env_vars.iter().enumerate() {
            if !command::managed_env(env) {
                rows.push((
                    RowId {
                        kind: OverrideKind::Env,
                        index,
                    },
                    env.key.clone(),
                    env.value.clone(),
                ));
            }
        }
        for (category, items) in [
            (OverrideKind::Wrapper, &self.custom_wrappers),
            (OverrideKind::Argument, &self.custom_args),
        ] {
            for (index, raw) in items.iter().enumerate() {
                if category == OverrideKind::Wrapper && PRESET_WRAPPERS.contains(&raw.as_str()) {
                    continue;
                }
                let words = params::launch_option_tokens(raw);
                let identifier = words.first().copied().unwrap_or(raw).to_string();
                let parameters = words.get(1..).unwrap_or_default().join(" ");
                rows.push((
                    RowId {
                        kind: category,
                        index,
                    },
                    identifier,
                    parameters,
                ));
            }
        }
        rows
    }
    pub(super) fn retain_bottom_text(&mut self, text: String) {
        if !self.bottom.ready {
            let (toggles, env, wrappers, args) = command::parse_options(&text);
            self.toggles = toggles;
            self.custom_env_vars = env;
            // Preserve saved multi-token row identities when they match the literal source.
            if !self
                .custom_wrappers
                .iter()
                .flat_map(|raw| params::launch_option_tokens(raw))
                .eq(wrappers.iter().map(String::as_str))
            {
                self.custom_wrappers = wrappers;
            }
            if !self
                .custom_args
                .iter()
                .flat_map(|raw| params::launch_option_tokens(raw))
                .eq(args.iter().map(String::as_str))
            {
                self.custom_args = args;
            }
        }
        let projection = compose_launch_options(
            &self.toggles,
            &self.custom_env_vars,
            &self.custom_wrappers,
            &self.custom_args,
        );
        self.bottom.retain(&text, projection);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_change_invalidates_validation_and_copy_state() {
        // Given a checked, copied immutable snapshot with retained literal spacing.
        let mut panels = BottomPanels::default();
        panels.retain(
            "QA='two words'\t%command% -novid",
            "QA='two words' %command% -novid".into(),
        );
        let previous = panels.snapshot.clone();
        panels.validation = Some(previous.feedback());
        panels.copied = true;
        // When a structured command input changes.
        panels.refresh("QA='two words' %command% -novid -fullscreen");
        // Then the old snapshot remains immutable and its result is invalidated.
        assert_eq!(previous.text(), "QA='two words'\t%command% -novid");
        assert_eq!(
            panels.snapshot.text(),
            "QA='two words'\t%command% -novid -fullscreen"
        );
        assert!(panels.validation.is_none());
        assert!(!panels.copied);
        assert!(!Rc::ptr_eq(&previous, &panels.snapshot));
    }
    #[test]
    fn unchanged_render_retains_the_exact_checked_snapshot() {
        // Given a checked snapshot with noncanonical whitespace.
        let mut panels = BottomPanels::default();
        panels.retain("QA=1\t%command%  -novid", "QA=1 %command% -novid".into());
        let previous = panels.snapshot.clone();
        panels.validation = Some(previous.feedback());
        // When only a filter or focus render occurs.
        panels.refresh("QA=1 %command% -novid");
        // Then validation stays bound to the same exact bytes.
        assert!(Rc::ptr_eq(&previous, &panels.snapshot));
        assert!(panels.validation.is_some());
    }
    #[test]
    fn retain_keeps_steam_literal_not_composed_projection() {
        // Steam-style quoting / absolute wrappers must survive load until the user edits.
        let mut panels = BottomPanels::default();
        let steam =
            r#"DXVK_CONFIG="dxgi.maxFrameRate = 60" /usr/bin/gamemoderun %command% --label "$1""#;
        panels.retain(
            steam,
            "DXVK_CONFIG=dxgi.maxFrameRate = 60 gamemoderun %command% --label $1".into(),
        );
        assert_eq!(panels.snapshot.text(), steam);
        assert_eq!(
            panels.text("DXVK_CONFIG=dxgi.maxFrameRate = 60 gamemoderun %command% --label $1"),
            steam
        );
    }

    fn snapshot_refresh_restores_literal_text_when_model_changes_are_reverted() {
        // Given retained whitespace and a command changed through a toggle.
        let mut panels = BottomPanels::default();
        panels.retain("QA=1\t%command%  -novid", "QA=1 %command% -novid".into());
        panels.refresh("DXVK_ASYNC=1 QA=1 %command% -novid");
        let changed = panels.snapshot.clone();
        // When the changed view renders again, then the toggle is reverted.
        panels.refresh("DXVK_ASYNC=1 QA=1 %command% -novid");
        assert!(Rc::ptr_eq(&changed, &panels.snapshot));
        panels.refresh("QA=1 %command% -novid");
        // Then the original literal text and its parsed spans are restored.
        assert_eq!(panels.snapshot.text(), "QA=1\t%command%  -novid");
        let token = &panels.snapshot.tokens()[1];
        assert_eq!(&panels.snapshot.text()[token.span.clone()], "%command%");
        assert!(panels.snapshot.editable());
    }
}
