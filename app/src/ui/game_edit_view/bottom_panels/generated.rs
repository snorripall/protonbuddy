use super::*;
use gpui_component::tooltip::Tooltip;

impl GameEditView {
    pub(in crate::ui::game_edit_view) fn render_launch_options(
        &self,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let snapshot = self.bottom.snapshot.clone();
        let copy_snapshot = snapshot.clone();
        let validate_snapshot = snapshot.clone();
        let available = self.bottom_available(cx);
        let inspectable = self.bottom.ready
            && !self.loading
            && !self.saving
            && !self.optimizing
            && self.pending_conflict.is_none()
            && !self.dlss_panel.read(cx).is_busy();
        let manual_gamemode = self
            .custom_wrappers
            .iter()
            .flat_map(|raw| params::launch_option_tokens(raw))
            .filter(|raw| PRESET_WRAPPERS.contains(raw))
            .count();
        let mut managed_wrappers = snapshot
            .tokens()
            .iter()
            .filter(|token| {
                matches!(token.kind, TokenKind::Wrapper(_))
                    && PRESET_WRAPPERS.contains(&&snapshot.text()[token.span.clone()])
            })
            .count()
            .saturating_sub(manual_gamemode);
        let chips = snapshot
            .tokens()
            .iter()
            .enumerate()
            .map(|(index, token)| {
                let raw = snapshot.text()[token.span.clone()].to_string();
                let full_raw = raw.clone();
                let system = match &token.kind {
                    TokenKind::Assignment { key, .. } => {
                        PRESET_ENV_VARS.contains(&raw.as_str())
                            || self
                                .custom_env_vars
                                .iter()
                                .any(|entry| entry.key == *key && command::managed_env(entry))
                    }
                    TokenKind::Wrapper(_) => {
                        if managed_wrappers > 0 && PRESET_WRAPPERS.contains(&raw.as_str()) {
                            managed_wrappers -= 1;
                            true
                        } else {
                            false
                        }
                    }
                    TokenKind::Command | TokenKind::Argument(_) => false,
                };
                let target = matches!(token.kind, TokenKind::Command);
                div()
                    .id(("command-token", index))
                    .min_w_0()
                    .max_w_full()
                    .truncate()
                    .px_2()
                    .py_1()
                    .border_1()
                    .border_color(theme.border)
                    .bg(if target { theme.primary } else { theme.muted })
                    .text_color(if target {
                        theme.primary_foreground
                    } else if system {
                        theme.accent_foreground
                    } else {
                        theme.warning
                    })
                    .child(raw)
                    .tooltip(move |window, cx| Tooltip::new(full_raw.clone()).build(window, cx))
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        v_flex().p_4().gap_3().min_w_0().bg(theme.popover).border_1().border_color(theme.border)
            .child(h_flex().justify_between().flex_wrap().gap_2()
                .child(div().text_lg().font_family(theme.mono_font_family.clone()).font_weight(FontWeight::SEMIBOLD).child("GENERATED LAUNCH COMMAND"))
                .child(h_flex().flex_wrap().gap_2().text_xs().font_family(theme.mono_font_family.clone())
                    .child(div().text_color(theme.accent_foreground).child("SYSTEM PARAMS"))
                    .child(div().text_color(theme.warning).child("USER OVERRIDES"))
                    .child(div().text_color(theme.primary).child("TARGET %command%"))))
            .child(div().text_xs().text_color(theme.muted_foreground).child(format!(
                "Steam Launch Options: {} — ProtonBuddy expands the stored recipe below at launch.",
                protonbuddy_lib::STEAM_WRAPPER_LAUNCH_OPTIONS
            )))
            .child(h_flex().flex_wrap().items_center().gap_3().p_3().min_w_0().bg(theme.background).border_1().border_color(theme.border)
                .child(h_flex().flex_1().min_w(px(300.)).flex_wrap().gap_2().text_sm().font_family(theme.mono_font_family.clone()).children(chips))
                .child(h_flex().flex_shrink_0().flex_wrap().gap_2()
                    .child(Button::new("copy-command").child(glyph(Glyph::Copy, theme.foreground)).label(if self.bottom.copied { "COPIED STRING" } else { "COPY STRING" }).disabled(!available).on_click(cx.listener(move |this, _, _, cx| {
                        if this.bottom_available(cx) && this.current_snapshot(&copy_snapshot) { cx.write_to_clipboard(ClipboardItem::new_string(copy_snapshot.text().to_owned())); this.bottom.copied = true; cx.notify(); }
                    })))
                    .child(Button::new("dry-test-command").child(glyph(Glyph::Terminal, theme.foreground)).label("RUN DRY TEST").disabled(!inspectable).on_click(cx.listener(move |this, _, _, cx| {
                        if this.bottom.ready && !this.loading && !this.saving && !this.optimizing && this.pending_conflict.is_none() && !this.dlss_panel.read(cx).is_busy() && this.current_snapshot(&validate_snapshot) { this.bottom.validation = Some(validate_snapshot.feedback()); cx.notify(); }
                    })))))
            .when_some(self.bottom.validation.clone(), |this, message| this.child(div().text_sm().child(message)))
            .when(!snapshot.editable(), |this| this.child(div().text_sm().text_color(theme.warning).child("Retained launch text needs literal syntax and exactly one target before editing. Run Dry Test for details.")))
    }
}
