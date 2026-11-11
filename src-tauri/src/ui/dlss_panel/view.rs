use super::DlssPanel;
use gpui::{Context, FontWeight, SharedString, div, prelude::*, px};
use gpui_component::{
    ActiveTheme, Disableable, Selectable, Sizable,
    button::{Button, ButtonVariant, ButtonVariants},
    h_flex,
    tag::Tag,
    v_flex,
};
use protonbuddy_lib::dlss::{
    DlssFeature, DlssScanStatus, presentation::ReleaseChoice, swap::SwapState,
};

impl DlssPanel {
    pub(super) fn render_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let muted_fg = theme.muted_foreground;
        let danger = theme.danger;
        let restorable = self
            .management()
            .any(|entry| matches!(entry.state, SwapState::Managed | SwapState::RecoveryNeeded));
        let has_feature = self
            .info
            .libraries
            .iter()
            .any(|library| library.feature == self.feature);

        v_flex()
            .w_full()
            .min_w_0()
            .gap_4()
            .p_4()
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .child(
                h_flex().justify_between().flex_wrap().gap_3()
                    .child(v_flex().gap_1()
                        .child(div().text_lg().font_family(theme.mono_font_family.clone()).font_weight(FontWeight::SEMIBOLD).child("UPSCALING & FRAME GENERATION"))
                        .child(div().text_sm().text_color(muted_fg).child(
                            self.gpu.as_ref().map_or("Detecting physical GPU...", |gpu| gpu.name.as_str()).to_owned(),
                        )))
                    .child(Tag::new().child(self.info.generation_label(self.feature))),
            )
            .child(
                h_flex().flex_wrap().gap_2()
                    .children(DlssFeature::ALL.into_iter().map(|feature| {
                        Button::new(SharedString::from(format!("dlss-feature-{feature:?}")))
                            .label(feature.label()).small()
                            .selected(self.feature == feature)
                            .disabled(self.busy)
                            .on_click(cx.listener(move |panel, _, _, cx| panel.select_feature(feature, cx)))
                    })),
            )
            .child(
                h_flex().flex_wrap().gap_4()
                    .child(div().text_sm().child(format!("Saved mode: {}", self.info.mode.label())))
                    .child(div().text_sm().text_color(muted_fg).child(
                        format!("{}: {}", self.feature.label(), self.info.status(self.feature).label()),
                    )),
            )
            .when(self.loading, |panel| panel.child(div().text_sm().child("Checking installed copies and available releases...")))
            .when(!self.loading && !has_feature, |panel| panel.child(
                div().text_sm().child(match self.info.scan {
                    DlssScanStatus::Complete => "This game has no installed DLL for this feature. A DLL switch cannot add game integration.",
                    DlssScanStatus::Partial | DlssScanStatus::Unavailable => "The automatic installation scan is incomplete. Some files could not be read.",
                }),
            ))
            .when(has_feature && !self.loading, |panel| {
                panel
                    .when_some(self.gpu.as_ref(), |panel, gpu| panel.child(
                        div().text_sm().text_color(muted_fg).child(gpu.guidance(self.feature)),
                    ))
                    .child(
                        div().flex().flex_wrap().gap_3()
                            .children(self.choices.iter().filter(|choice| choice.feature == self.feature)
                                .map(|choice| self.render_choice(choice, cx).into_any_element())),
                    )
                    .child(div().text_sm().child(
                        "Choose a generation to download it automatically. Save applies it to all matching DLL copies. Close the game before saving.",
                    ))
                    .child(div().text_sm().text_color(muted_fg).child(
                        "Downloads use NVIDIA's SDK license. Originals are kept for Restore.",
                    ))
                    .child(
                        h_flex().flex_wrap().gap_2()
                            .child(
                                Button::new("dlss-restore").label("Restore original")
                                    .with_variant(ButtonVariant::Secondary)
                                    .disabled(self.busy || !restorable)
                                    .on_click(cx.listener(|panel, _, window, cx| panel.confirm_restore(window, cx))),
                            ),
                    )
            })
            .when_some(self.error.clone(), |panel, error| panel.child(
                div().text_sm().text_color(danger).child(format!("DLSS: {error}")),
            ))
            .when_some(self.message.clone(), |panel, message| panel.child(div().text_sm().child(message)))
            .when(self.management().any(|entry| entry.state == SwapState::RecoveryNeeded), |panel| {
                panel.child(div().text_sm().child("An interrupted operation needs recovery. Restore original will proceed only if the saved target still matches."))
            })
            .when(self.management().any(|entry| entry.state == SwapState::Conflict), |panel| {
                panel.child(div().text_sm().text_color(danger).child("The managed DLL changed outside ProtonBuddy. No overwrite or forced restore is allowed."))
            })
            .child(
                h_flex().flex_wrap().gap_2()
                    .child(Button::new("dlss-details").label(if self.details_open { "Hide installed details" } else { "Installed details" })
                        .with_variant(ButtonVariant::Secondary).small()
                        .on_click(cx.listener(|panel, _, _, cx| {
                            panel.details_open = !panel.details_open; cx.notify();
                        })))
                    ,
            )
            .when(self.details_open, |panel| panel.child(self.render_details(cx)))
            .child(
                div().text_sm().text_color(muted_fg).child(
                    "Libraries are scanned automatically when this game opens and after changes. Generation labels describe installed capabilities, not active use. Quality and model presets are controlled by the game. DLSS 5 needs RTX 50 and game integration, not a DLL replacement.",
                ),
            )
    }

    fn render_choice(&self, choice: &ReleaseChoice, cx: &mut Context<Self>) -> impl IntoElement {
        let selected = self
            .selected_choice()
            .is_some_and(|selected| selected.package_id == choice.package_id);
        let downloading = self
            .downloading
            .as_ref()
            .is_some_and(|downloading| downloading.package_id == choice.package_id);
        let supported = self
            .gpu
            .as_ref()
            .and_then(|gpu| gpu.supports(choice.feature))
            == Some(true);
        let manageable = self.management().next().is_some()
            && self.management().all(|entry| {
                matches!(
                    entry.state,
                    SwapState::Unmanaged | SwapState::Restored | SwapState::Managed
                )
            });
        let recommended = self
            .gpu
            .as_ref()
            .and_then(|gpu| gpu.recommended(self.feature))
            == Some(choice.generation);
        let current = choice.is_installed(&self.info);
        let package = choice.package_id.clone();
        v_flex()
            .flex_1()
            .min_w(px(220.))
            .gap_2()
            .p_3()
            .bg(if selected {
                cx.theme().muted
            } else {
                cx.theme().sidebar
            })
            .border_1()
            .border_color(cx.theme().border)
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(
                        div()
                            .text_lg()
                            .font_family(cx.theme().mono_font_family.clone())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(choice.generation.label()),
                    )
                    .when(recommended, |view| {
                        view.child(Tag::new().child("Recommended"))
                    }),
            )
            .child(
                div()
                    .text_sm()
                    .min_w_0()
                    .text_color(cx.theme().muted_foreground)
                    .child(choice.generation.description(choice.feature)),
            )
            .child(
                div()
                    .text_sm()
                    .font_family(cx.theme().mono_font_family.clone())
                    .when(current, |view| view.child("Installed")),
            )
            .child(
                div().mt_auto().w_full().child(
                    Button::new(SharedString::from(format!("choose-{package}")))
                        .label(if downloading {
                            "Downloading..."
                        } else if selected {
                            "Selected"
                        } else {
                            "Select"
                        })
                        .selected(selected)
                        .loading(downloading)
                        .w_full()
                        .small()
                        .disabled(self.busy || !supported || !manageable)
                        .on_click(cx.listener(move |panel, _, _, cx| {
                            panel.select_release(&package, cx);
                        })),
                ),
            )
    }
}
