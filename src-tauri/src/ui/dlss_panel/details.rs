use super::DlssPanel;
use gpui::{Context, FontWeight, div, prelude::*};
use gpui_component::{ActiveTheme, v_flex};
use protonbuddy_lib::dlss::DlssFeature;

impl DlssPanel {
    pub(super) fn render_details(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted = theme.muted_foreground;
        v_flex()
            .w_full()
            .min_w_0()
            .gap_3()
            .p_3()
            .bg(theme.sidebar)
            .border_1()
            .border_color(theme.border)
            .children(DlssFeature::ALL.into_iter().map(|feature| {
                v_flex()
                    .min_w_0()
                    .gap_1()
                    .child(
                        div()
                            .text_sm()
                            .font_family(theme.mono_font_family.clone())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!(
                                "{} - {}",
                                feature.label(),
                                self.info.generation_label(feature),
                            )),
                    )
                    .child(div().text_sm().text_color(muted).child(format!(
                        "{} | {}",
                        self.info.availability(feature),
                        self.info.status(feature).label(),
                    )))
                    .children(
                        self.info
                            .libraries
                            .iter()
                            .filter(|library| library.feature == feature)
                            .map(|library| {
                                div()
                                    .min_w_0()
                                    .text_sm()
                                    .font_family(theme.mono_font_family.clone())
                                    .child(format!(
                                        "{} (DLL {})",
                                        library.path,
                                        library.version.as_deref().unwrap_or("version unknown"),
                                    ))
                            }),
                    )
            }))
            .when_some(
                self.selections
                    .iter()
                    .find(|choice| choice.feature == self.feature),
                |view, choice| {
                    view.child(div().text_sm().child(format!(
                        "Pending release: {} ({})",
                        choice.generation.label(),
                        choice.version
                    )))
                },
            )
            .when_some(self.info.settings_source.clone(), |view, source| {
                view.child(
                    div()
                        .text_sm()
                        .text_color(muted)
                        .child(format!("Saved settings: {source}")),
                )
            })
    }
}
