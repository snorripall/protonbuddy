use super::AppView;
use gpui::{
    Context, FontWeight, InteractiveElement, IntoElement, MouseButton, Window, div, prelude::*, px,
};
use gpui_component::{
    ActiveTheme, Disableable, Sizable,
    button::{Button, ButtonVariants},
};

impl AppView {
    pub(super) fn render_settings_placeholder(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let muted = cx.theme().muted_foreground;
        let border = cx.theme().border;
        let primary = cx.theme().primary;
        let switch_track = cx.theme().switch;
        let switch_thumb = cx.theme().switch_thumb;
        let settings_loaded = self.settings_loaded;
        let dark_mode = self.settings.dark_mode;
        let telemetry = self.settings.telemetry_enabled();
        let crash = self.settings.crash_report_enabled();
        let check_updates = self.settings.check_for_updates;
        let persistence = self.persistence.message();
        let update_status = self.update_status.clone();
        let report_status = self.report_status.clone();

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(
                // Same 64px chrome row as nav brand / GAMES LIBRARY / RELEASE NOTES.
                div()
                    .h(px(64.))
                    .px_4()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(border)
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("SETTINGS"),
            )
            .child(
                div()
                    .id("settings-scroll")
                    .flex_1()
                    .min_h(px(0.))
                    .overflow_y_scroll()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        Button::new("toggle-dark-mode")
                            .w_full()
                            .justify_start()
                            .label(if dark_mode {
                                "Switch to Light Mode"
                            } else {
                                "Switch to Dark Mode"
                            })
                            .disabled(!settings_loaded)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_dark_mode(window, cx);
                            })),
                    )
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child("Steam discovery is automatic. Prefixes are resolved per game."),
                    )
                    .child(pill_switch(
                        "telemetry-toggle",
                        "Share anonymized telemetry",
                        telemetry,
                        !settings_loaded,
                        primary,
                        switch_track,
                        switch_thumb,
                        cx.listener(|this, value: &bool, _, cx| {
                            this.set_telemetry_consent(*value, cx);
                        }),
                    ))
                    .child(pill_switch(
                        "crash-report-toggle",
                        "Allow crash and bug reports",
                        crash,
                        !settings_loaded,
                        primary,
                        switch_track,
                        switch_thumb,
                        cx.listener(|this, value: &bool, _, cx| {
                            this.set_crash_report_consent(*value, cx);
                        }),
                    ))
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(
                                "Crash reports are separate from launch-option telemetry. When enabled, reports may include app version, OS/GPU summary, and a redacted log excerpt. Uploads use a silent install credential—no account.",
                            ),
                    )
                    .child(pill_switch(
                        "check-for-updates-toggle",
                        "Check for updates on startup",
                        check_updates,
                        !settings_loaded,
                        primary,
                        switch_track,
                        switch_thumb,
                        cx.listener(|this, value: &bool, _, cx| {
                            this.set_check_for_updates(*value, cx);
                        }),
                    ))
                    .child(
                        div()
                            .text_sm()
                            .text_color(muted)
                            .child(
                                "Looks for newer GitHub Releases after launch. AppImage installs can download a verified update after you choose Update; package installs open the release page only.",
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .items_start()
                            .child(
                                Button::new("check-for-updates-now")
                                    .text()
                                    .justify_start()
                                    .label("Check now")
                                    .disabled(!settings_loaded)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.check_for_updates_now(window, cx);
                                    })),
                            )
                            .when_some(update_status, |this, status| {
                                this.child(div().text_sm().text_color(muted).child(status))
                            })
                            .child(
                                Button::new("release-notes")
                                    .text()
                                    .justify_start()
                                    .label("Release notes")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.open_release_notes(cx);
                                    })),
                            )
                            .child(
                                Button::new("report-problem")
                                    .text()
                                    .justify_start()
                                    .label("Report a problem")
                                    .disabled(!settings_loaded)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_report_problem_dialog(window, cx);
                                    })),
                            )
                            .when_some(report_status, |this, status| {
                                this.child(div().text_sm().text_color(muted).child(status))
                            }),
                    )
                    .child(div().text_sm().text_color(muted).child(persistence))
                    .child(
                        div()
                            .pt_2()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div().text_sm().text_color(muted).child(
                                    "Initial recommendation data comes from ProtonDB by bdefore, licensed under ODbL.",
                                ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_row()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("credit-protondb")
                                            .text()
                                            .small()
                                            .label("ProtonDB")
                                            .text_color(muted)
                                            .on_click(cx.listener(|_, _, _, cx| {
                                                cx.open_url("https://www.protondb.com/");
                                            })),
                                    )
                                    .child(div().text_sm().text_color(muted).child("·"))
                                    .child(
                                        Button::new("credit-protondb-data")
                                            .text()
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

/// Pill toggle that ignores `theme.radius` (kept at 0 for sharp cards/buttons).
/// gpui-component `Switch` only pills when `theme.radius >= 4`.
fn pill_switch(
    id: &'static str,
    label: &'static str,
    checked: bool,
    disabled: bool,
    primary: gpui::Hsla,
    track_off: gpui::Hsla,
    thumb: gpui::Hsla,
    on_click: impl Fn(&bool, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    // Match gpui-component Switch geometry, but force pill radius (theme.radius is 0).
    let bg_width = px(36.);
    let bg_height = px(20.);
    let thumb_size = px(16.);
    let inset = px(2.);
    let track = if checked { primary } else { track_off };
    let thumb_color = if disabled { thumb.alpha(0.35) } else { thumb };
    let track_color = if disabled && checked {
        track.alpha(0.5)
    } else {
        track
    };

    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .opacity(if disabled { 0.6 } else { 1.0 })
        .child(
            div()
                .w(bg_width)
                .h(bg_height)
                .rounded(bg_height)
                .flex()
                .items_center()
                .px(inset)
                .when(checked, |d| d.justify_end())
                .when(!checked, |d| d.justify_start())
                .bg(track_color)
                .flex_shrink_0()
                .child(
                    div()
                        .rounded(thumb_size)
                        .bg(thumb_color)
                        .size(thumb_size)
                        .flex_shrink_0(),
                ),
        )
        .child(div().text_base().child(label))
        .when(!disabled, |this| {
            this.cursor_pointer().on_mouse_down(MouseButton::Left, move |_, window, cx| {
                on_click(&!checked, window, cx);
            })
        })
}
