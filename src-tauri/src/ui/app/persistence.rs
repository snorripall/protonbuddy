use super::AppView;
use crate::ui::settings::SaveState;
use gpui::{Context, Window};
use gpui_component::theme::ThemeMode;
use protonbuddy_lib::settings;

impl AppView {
    pub(super) fn load_settings(&mut self, window: &Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async { settings::load_checked(&settings::settings_path()?) })
                .await;
            if let Err(error) = this.update_in(cx, |view, window, cx| {
                match result {
                    Ok(settings) => {
                        view.settings = settings;
                        view.settings_loaded = true;
                        view.persistence.state = SaveState::Ready;
                        crate::ui::theme::apply(
                            if view.settings.dark_mode {
                                ThemeMode::Dark
                            } else {
                                ThemeMode::Light
                            },
                            window,
                            cx,
                        );
                        view.prompt_telemetry_consent(window, cx);
                    }
                    Err(error) => {
                        tracing::warn!(%error, "Native settings load failed; editing disabled");
                        view.persistence.state = SaveState::Failed(error);
                    }
                }
                cx.notify();
            }) {
                tracing::debug!(%error, "Window closed before settings loaded");
            }
        })
        .detach();
    }

    pub(super) fn toggle_dark_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.dark_mode = !self.settings.dark_mode;
        crate::ui::theme::apply(
            if self.settings.dark_mode {
                ThemeMode::Dark
            } else {
                ThemeMode::Light
            },
            window,
            cx,
        );
        self.persist_settings(cx);
    }

    pub(super) fn set_telemetry_consent(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.telemetry_consent = Some(enabled);
        self.persist_settings(cx);
    }

    fn persist_settings(&mut self, cx: &mut Context<Self>) {
        let Some(snapshot) = self.persistence.begin(&self.settings) else {
            cx.notify();
            return;
        };
        cx.notify();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { settings::save(&snapshot) })
                .await;
            if let Err(error) = this.update(cx, |view, cx| {
                if view.persistence.complete(&view.settings, result) {
                    view.persist_settings(cx);
                }
                cx.notify();
            }) {
                tracing::debug!(%error, "Window closed before settings save completed");
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::settings::AppSettings;
    use crate::ui::settings::SettingsPersistence;
    use protonbuddy_lib::settings::{SaveOutcome, SettingsError};

    #[test]
    fn settings_save_coalesces_newest_intent_when_completions_are_stale() {
        // Given a write in flight and newer theme/consent changes.
        let initial = AppSettings::default();
        let latest = AppSettings {
            dark_mode: true,
            telemetry_consent: Some(false),
            ..initial.clone()
        };
        let mut queue = SettingsPersistence::default();
        assert_eq!(queue.begin(&initial), Some(initial));
        assert_eq!(queue.begin(&latest), None);
        // When the older write fails.
        let again = queue.complete(&latest, Err(SettingsError::InvalidPath));
        // Then a fresh write is required and stale failure does not replace user intent.
        assert!(again);
        assert_eq!(queue.begin(&latest), Some(latest));
    }

    #[test]
    fn settings_save_reports_failure_when_latest_write_fails() {
        // Given the latest snapshot in flight.
        let settings = AppSettings::default();
        let mut queue = SettingsPersistence::default();
        queue.begin(&settings).unwrap();
        // When its real result is failure.
        let again = queue.complete(&settings, Err(SettingsError::InvalidPath));
        // Then there is no false saved state or unbounded retry.
        assert!(!again);
        assert_eq!(queue.state, SaveState::Failed(SettingsError::InvalidPath));
    }

    #[test]
    fn settings_save_handles_repeated_changes_when_pending_snapshot_returns_to_initial() {
        // Given repeated user changes while one snapshot writes.
        let initial = AppSettings::default();
        let changed = AppSettings {
            dark_mode: true,
            ..initial.clone()
        };
        let mut queue = SettingsPersistence::default();
        queue.begin(&initial).unwrap();
        queue.begin(&changed);
        queue.begin(&initial);
        // When that snapshot succeeds.
        let again = queue.complete(&initial, Ok(SaveOutcome::Saved));
        // Then no redundant stale write is launched.
        assert!(!again);
        assert_eq!(queue.state, SaveState::Saved);
    }
}
