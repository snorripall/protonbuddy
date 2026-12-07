use super::AppView;
use gpui::{Context, div, prelude::*, px};
use gpui_component::{
    ActiveTheme, Disableable, Sizable,
    button::{Button, ButtonVariants},
    switch::Switch,
};

impl AppView {
    pub(super) fn render_settings_placeholder(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        div().flex_1().min_w_0().h_full().p_4().child(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .h_full()
                .child(
                    div()
                        .h(px(48.))
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_lg()
                        .child("SETTINGS"),
                )
                .child(
                    Button::new("toggle-dark-mode")
                        .label(if self.settings.dark_mode {
                            "Switch to Light Mode"
                        } else {
                            "Switch to Dark Mode"
                        })
                        .disabled(!self.settings_loaded)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.toggle_dark_mode(window, cx);
                        })),
                )
                .child("Steam discovery is automatic. Prefixes are resolved per game.")
                .child(
                    Switch::new("telemetry-toggle")
                        .label("Share anonymized telemetry")
                        .checked(self.settings.telemetry_enabled())
                        .disabled(!self.settings_loaded)
                        .on_click(cx.listener(|this, value: &bool, _, cx| {
                            this.set_telemetry_consent(*value, cx);
                        })),
                )
                .child(
                    Switch::new("crash-report-toggle")
                        .label("Allow crash and bug reports")
                        .checked(self.settings.crash_report_enabled())
                        .disabled(!self.settings_loaded)
                        .on_click(cx.listener(|this, value: &bool, _, cx| {
                            this.set_crash_report_consent(*value, cx);
                        })),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(
                            "Crash reports are separate from launch-option telemetry. When enabled, reports may include app version, OS/GPU summary, and a redacted log excerpt. Uploads use a silent install credential—no account.",
                        ),
                )
                .child(
                    Switch::new("check-for-updates-toggle")
                        .label("Check for updates on startup")
                        .checked(self.settings.check_for_updates)
                        .disabled(!self.settings_loaded)
                        .on_click(cx.listener(|this, value: &bool, _, cx| {
                            this.set_check_for_updates(*value, cx);
                        })),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(
                            "Looks for newer GitHub Releases after launch. AppImage installs can download a verified update after you choose Update; package installs open the release page only.",
                        ),
                )
                .child(
                    Button::new("check-for-updates-now")
                        .label("Check now")
                        .disabled(!self.settings_loaded)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.check_for_updates_now(window, cx);
                        })),
                )
                .when_some(self.update_status.clone(), |this, status| {
                    this.child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(status),
                    )
                })
                .child(
                    Button::new("release-notes")
                        .label("Release notes")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_release_notes_dialog(window, cx);
                        })),
                )
                .child(
                    Button::new("report-problem")
                        .label("Report a problem")
                        .disabled(!self.settings_loaded)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.open_report_problem_dialog(window, cx);
                        })),
                )
                .when_some(self.report_status.clone(), |this, status| {
                    this.child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(status),
                    )
                })
                .child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(self.persistence.message()),
                )
                .child(
                    div()
                        .mt_auto()
                        .pt_6()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .text_color(muted)
                                .child(
                                    "Initial recommendation data comes from ProtonDB by bdefore, licensed under ODbL.",
                                ),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .items_center()
                                .gap_2()
                                .child(
                                    Button::new("credit-protondb")
                                        .ghost()
                                        .small()
                                        .label("ProtonDB")
                                        .text_color(muted)
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.open_url("https://www.protondb.com/");
                                        })),
                                )
                                .child(
                                    Button::new("credit-protondb-data")
                                        .ghost()
                                        .small()
                                        .label("protondb-data")
                                        .text_color(muted)
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.open_url(
                                                "https://github.com/bdefore/protondb-data",
                                            );
                                        })),
                                ),
                        ),
                ),
        )
    }
}
