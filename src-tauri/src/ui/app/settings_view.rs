use super::AppView;
use gpui::{Context, div, prelude::*, px};
use gpui_component::{ActiveTheme, Disableable, button::Button, switch::Switch};

impl AppView {
    pub(super) fn render_settings_placeholder(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div().flex_1().min_w_0().p_4().child(
            div()
                .flex()
                .flex_col()
                .gap_4()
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
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(self.persistence.message()),
                ),
        )
    }
}
