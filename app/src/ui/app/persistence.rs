use super::AppView;
use crate::ui::settings::SaveState;
use gpui::{Context, Window, div, prelude::*, px};
use gpui_component::{WindowExt, theme::ThemeMode};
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
                        // Telemetry consent chains into crash prompt on dismiss.
                        // Only open crash immediately when telemetry is already decided.
                        if view.settings.should_prompt_consent() {
                            view.prompt_telemetry_consent(window, cx);
                        } else {
                            view.prompt_crash_report(window, cx);
                        }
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

    pub(super) fn set_crash_report_consent(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.crash_report_consent = Some(enabled);
        self.persist_settings(cx);
    }

    /// Persist current settings after in-memory crash-dialog updates.
    pub(super) fn persist_settings_now(&mut self, cx: &mut Context<Self>) {
        self.persist_settings(cx);
    }

    #[cfg(feature = "telemetry")]
    pub(super) fn submit_pending_crash_report(&mut self, cx: &mut Context<Self>) {
        if !self.settings.crash_report_enabled() {
            return;
        }
        self.report_status = Some("Sending crash report…".to_string());
        cx.notify();
        let settings = self.settings.clone();
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let hw = protonbuddy_lib::system::get_system_info();
                    let transport = protonbuddy_lib::telemetry::AttohttpcTransport;
                    protonbuddy_lib::bugreport::submit_pending_crash(
                        &transport, &settings, &hw, None,
                    )
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.report_status = Some(match result {
                    Ok(Some(_)) => "Crash report sent. Thank you.".to_string(),
                    Ok(None) => "No pending crash dump to send.".to_string(),
                    Err(error) => format!("Could not send crash report: {error}"),
                });
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(not(feature = "telemetry"))]
    pub(super) fn submit_pending_crash_report(&mut self, cx: &mut Context<Self>) {
        self.report_status =
            Some("Crash reporting requires the telemetry build feature.".to_string());
        cx.notify();
    }

    pub(super) fn open_report_problem_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let view = cx.weak_entity();
        window.open_dialog(cx, move |dialog, _, _cx| {
            let view_ok = view.clone();
            let view_cancel = view.clone();
            dialog
                .title("Report a problem")
                .w(px(520.))
                .child(
                    div().text_sm().child(
                        "Send a diagnostic report with app version, OS/GPU summary, a redacted log excerpt, and any pending crash dump. No Steam account data, passwords, or absolute home paths are uploaded.",
                    ),
                )
                .child(
                    div().text_sm().child(
                        "Sending enables crash/bug report consent if it was unset. Uploads use a silent install credential—no account setup.",
                    ),
                )
                .button_props(
                    gpui_component::dialog::DialogButtonProps::default()
                        .ok_text("Send report")
                        .cancel_text("Cancel"),
                )
                .confirm()
                .keyboard(false)
                .on_ok(move |_, _, cx| {
                    view_ok
                        .update(cx, |this, cx| {
                            // Only enable the stored toggle when consent was never set.
                            // An explicit opt-out must stay off; Send is one-shot consent.
                            if this.settings.crash_report_consent.is_none() {
                                this.set_crash_report_consent(true, cx);
                            }
                            this.submit_user_problem_report(cx);
                        })
                        .is_ok()
                })
                .on_cancel(move |_, _, cx| view_cancel.update(cx, |_, _| {}).is_ok())
        });
    }

    #[cfg(feature = "telemetry")]
    pub(super) fn submit_user_problem_report(&mut self, cx: &mut Context<Self>) {
        self.report_status = Some("Sending problem report…".to_string());
        cx.notify();
        let settings = self.settings.clone();
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let hw = protonbuddy_lib::system::get_system_info();
                    let transport = protonbuddy_lib::telemetry::AttohttpcTransport;
                    protonbuddy_lib::bugreport::submit_user_report(
                        &transport, &settings, &hw, None,
                    )
                })
                .await;
            let _ = this.update(cx, |view, cx| {
                view.report_status = Some(match result {
                    Ok(()) => "Problem report sent. Thank you.".to_string(),
                    Err(error) => format!("Could not send report: {error}"),
                });
                cx.notify();
            });
        })
        .detach();
    }

    #[cfg(not(feature = "telemetry"))]
    pub(super) fn submit_user_problem_report(&mut self, cx: &mut Context<Self>) {
        self.report_status =
            Some("Problem reporting requires the telemetry build feature.".to_string());
        cx.notify();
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
