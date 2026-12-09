use super::AppView;
use crate::ui::components::{
    dialog_body, style_dialog_w, DIALOG_WIDTH_COMFORTABLE, DIALOG_WIDTH_STANDARD,
};
use gpui::{Context, ParentElement, Window};
use gpui_component::{WindowExt, dialog::DialogButtonProps};

impl AppView {
    pub(super) fn prompt_telemetry_consent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.should_prompt_consent() {
            let view = cx.weak_entity();
            // The window root is installed only after this constructor returns.
            window.defer(cx, move |window, cx| {
                window.open_dialog(cx, move |dialog, _, cx| {
                    let view_ok = view.clone();
                    let view_cancel = view.clone();
                    style_dialog_w(dialog, DIALOG_WIDTH_STANDARD, cx)
                        .title("Help improve ProtonBuddy?")
                        .child(dialog_body(
                            "Share anonymized, optional telemetry with ProtonBuddy to help recommend the best launch options for your hardware. If enabled, the following data is sent:",
                        ))
                        .child(dialog_body(
                            "• A salted hardware fingerprint and hardware bucket\n\
                             • App version, game ID, and launch options you use\n\
                             • Hardware: CPU brand, GPU, RAM, distro, kernel, GPU driver\n\
                             • Optional average FPS",
                        ))
                        .child(dialog_body(
                            "No personal information, file paths, or IP addresses are stored. Uploads use a silent install credential (no account). You can change this anytime in Settings.",
                        ))
                        .button_props(
                            DialogButtonProps::default()
                                .ok_text("Enable telemetry")
                                .cancel_text("No thanks"),
                        )
                        .confirm()
                        .on_ok(move |_, window, cx| {
                            view_ok
                                .update(cx, |this, cx| {
                                    this.set_telemetry_consent(true, cx);
                                    // Chain after telemetry so two confirm overlays never stack.
                                    this.prompt_crash_report(window, cx);
                                })
                                .is_ok()
                        })
                        .on_cancel(move |_, window, cx| {
                            view_cancel
                                .update(cx, |this, cx| {
                                    this.set_telemetry_consent(false, cx);
                                    this.prompt_crash_report(window, cx);
                                })
                                .is_ok()
                        })
                });
            });
        }
    }

    /// After a local panic dump is found, ask whether to send a crash report.
    ///
    /// Shown at most once per dump identity. "Not now" / "Send report" both
    /// persist that dump as handled so relaunch will not re-prompt until a new
    /// crash log exists. Global opt-out (`crash_report_consent == false`) still
    /// suppresses the dialog entirely.
    pub(super) fn prompt_crash_report(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.crash_report_consent == Some(false) {
            self.maybe_start_update_check(window, cx);
            return;
        }
        let Some((_path, dump_id)) = protonbuddy_lib::logging::newest_unhandled_crash(
            &self.settings.handled_crash_dumps,
        ) else {
            self.maybe_start_update_check(window, cx);
            return;
        };
        let view = cx.weak_entity();
        let needs_consent = self.settings.should_prompt_crash_consent();
        window.defer(cx, move |window, cx| {
            window.open_dialog(cx, move |dialog, _, cx| {
                let view_ok = view.clone();
                let view_cancel = view.clone();
                let dump_id_ok = dump_id.clone();
                let dump_id_cancel = dump_id.clone();
                style_dialog_w(dialog, DIALOG_WIDTH_COMFORTABLE, cx)
                    .title("Send crash report?")
                    .child(dialog_body(
                        "ProtonBuddy found a crash dump from a previous session. With your permission, a report can be sent including:",
                    ))
                    .child(dialog_body(
                        "• App version and OS/GPU summary\n\
                         • Redacted panic message and a short log excerpt\n\
                         • No Steam account data, file paths, or passwords",
                    ))
                    .child(dialog_body(
                        "Crash reporting is separate from launch-option telemetry. Uploads use a silent install credential (no account). You can change this in Settings.",
                    ))
                    .button_props(
                        DialogButtonProps::default()
                            .ok_text(if needs_consent {
                                "Enable and send"
                            } else {
                                "Send report"
                            })
                            .cancel_text(if needs_consent {
                                "No thanks"
                            } else {
                                "Not now"
                            }),
                    )
                    .confirm()
                    .on_ok(move |_, window, cx| {
                        view_ok
                            .update(cx, |this, cx| {
                                this.settings.mark_crash_dump_handled(dump_id_ok.clone());
                                this.settings.crash_report_consent = Some(true);
                                this.persist_settings_now(cx);
                                this.submit_pending_crash_report(cx);
                                // Update check after consent chain so modals never stack.
                                this.maybe_start_update_check(window, cx);
                            })
                            .is_ok()
                    })
                    .on_cancel(move |_, window, cx| {
                        view_cancel
                            .update(cx, |this, cx| {
                                this.settings.mark_crash_dump_handled(dump_id_cancel.clone());
                                if this.settings.should_prompt_crash_consent() {
                                    this.settings.crash_report_consent = Some(false);
                                }
                                this.persist_settings_now(cx);
                                this.maybe_start_update_check(window, cx);
                            })
                            .is_ok()
                    })
            });
        });
    }
}
