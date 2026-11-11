use super::AppView;
use gpui::{Context, Window, div, prelude::*, px};
use gpui_component::{WindowExt, dialog::DialogButtonProps};

impl AppView {
    pub(super) fn prompt_telemetry_consent(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings.should_prompt_consent() {
            let view = cx.weak_entity();
            // The window root is installed only after this constructor returns.
            window.defer(cx, move |window, cx| {
                window.open_dialog(cx, move |dialog, _, _cx| {
                    let view_ok = view.clone();
                    let view_cancel = view.clone();
                    dialog
                        .title("Help improve ProtonBuddy?")
                        .w(px(480.))
                        .child(
                            div().text_sm().child(
                                "Share anonymized, optional telemetry with ProtonBuddy to help recommend the best launch options for your hardware. If enabled, the following data is sent:",
                            ),
                        )
                        .child(
                            div().text_sm().child(
                                "• A salted hardware fingerprint and hardware bucket\n\
                                 • App version, game ID, and launch options you use\n\
                                 • Hardware: CPU brand, GPU, RAM, distro, kernel, GPU driver\n\
                                 • Optional average FPS",
                            ),
                        )
                        .child(
                            div().text_sm().child(
                                "No personal information, file paths, or IP addresses are stored. You can change this anytime in Settings.",
                            ),
                        )
                        .button_props(
                            DialogButtonProps::default()
                                .ok_text("Enable telemetry")
                                .cancel_text("No thanks"),
                        )
                        .confirm()
                        .keyboard(false)
                        .on_ok(move |_, _, cx| {
                            view_ok
                                .update(cx, |this, cx| {
                                    this.set_telemetry_consent(true, cx);
                                })
                                .is_ok()
                        })
                        .on_cancel(move |_, _, cx| {
                            view_cancel
                                .update(cx, |this, cx| {
                                    this.set_telemetry_consent(false, cx);
                                })
                                .is_ok()
                        })
                });
            });
        }
    }
}
