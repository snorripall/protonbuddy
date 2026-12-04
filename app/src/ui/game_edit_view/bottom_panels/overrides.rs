use super::*;
use gpui_component::tooltip::Tooltip;

mod form;

impl GameEditView {
    pub(in crate::ui::game_edit_view) fn render_custom_options(
        &self,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let rows = self.manual_rows();
        let available = self.bottom_available(cx);
        let counts =
            OverrideKind::ALL.map(|kind| rows.iter().filter(|(id, _, _)| id.kind == kind).count());
        let mut filters = Vec::new();
        for (index, (filter, label, count)) in [
            (None, "ALL OVERRIDES", rows.len()),
            (Some(OverrideKind::Env), "ENV VARIABLES", counts[0]),
            (Some(OverrideKind::Wrapper), "WRAPPERS", counts[1]),
            (Some(OverrideKind::Argument), "LAUNCH ARGS", counts[2]),
        ]
        .into_iter()
        .enumerate()
        {
            filters.push(
                Button::new(("override-filter", index))
                    .label(format!(
                        "{} {label} ({count})",
                        if self.bottom.filter == filter {
                            ">"
                        } else {
                            ""
                        }
                    ))
                    .small()
                    .with_variant(if self.bottom.filter == filter {
                        ButtonVariant::Secondary
                    } else {
                        ButtonVariant::Ghost
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.bottom.filter = filter;
                        cx.notify();
                    }))
                    .into_any_element(),
            );
        }
        let visible: Vec<_> = rows
            .into_iter()
            .filter(|(id, _, _)| self.bottom.filter.is_none_or(|filter| filter == id.kind))
            .collect();
        let empty = visible.is_empty();
        let entries = visible
            .into_iter()
            .map(|(id, identifier, value)| {
                let snapshot = self.bottom.snapshot.clone();
                let color = match id.kind {
                    OverrideKind::Env => theme.accent_foreground,
                    OverrideKind::Wrapper => theme.warning,
                    OverrideKind::Argument => theme.foreground,
                };
                let full_identifier = identifier.clone();
                let full_value = value.clone();
                h_flex()
                    .min_w_0()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .w(px(82.))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(color)
                            .child(id.kind.label()),
                    )
                    .child(
                        div()
                            .id(("override-identifier", entries_id(id)))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .text_color(color)
                            .child(identifier)
                            .tooltip(move |window, cx| {
                                Tooltip::new(full_identifier.clone()).build(window, cx)
                            }),
                    )
                    .child(
                        div()
                            .id(("override-value", entries_id(id)))
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(if value.is_empty() {
                                match id.kind {
                                    OverrideKind::Env => "= (empty value)",
                                    OverrideKind::Wrapper => "Before %command%",
                                    OverrideKind::Argument => "After %command%",
                                }
                                .into()
                            } else {
                                value
                            })
                            .tooltip(move |window, cx| {
                                Tooltip::new(full_value.clone()).build(window, cx)
                            }),
                    )
                    .child(
                        h_flex().w(px(64.)).flex_shrink_0().justify_end().child(
                            Button::new(("remove-override", entries_id(id)))
                                .child(glyph(Glyph::Trash, theme.muted_foreground))
                                .tooltip("Remove manual override")
                                .with_variant(ButtonVariant::Ghost)
                                .disabled(!available)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.remove_override(id, snapshot.clone(), cx)
                                })),
                        ),
                    )
                    .into_any_element()
            })
            .collect::<Vec<_>>();
        let total: usize = counts.iter().sum();
        v_flex().min_w_0().p_4().gap_3().bg(theme.popover).border_1().border_color(theme.border)
            .child(h_flex().flex_wrap().justify_between().gap_2()
                .child(div().text_lg().font_family(theme.mono_font_family.clone()).font_weight(FontWeight::SEMIBOLD).child("CUSTOM USER OVERRIDES & ARGUMENTS"))
                .child(h_flex().flex_wrap().gap_2().text_xs()
                    .child(div().text_color(theme.primary).child(format!("{total} ACTIVE MANUAL OVERRIDES")))
                    .child(div().text_color(theme.muted_foreground).child("APPENDED TO RUNTIME"))))
            .child(h_flex().min_w_0().items_start().gap_2().p_3().bg(theme.muted).border_l_2().border_color(theme.primary)
                .child(glyph(Glyph::Info, theme.primary))
                .child(div().flex_1().min_w_0().text_sm().text_color(theme.muted_foreground).child("Parameters configured via engine booster toggles and the controls above are managed automatically. Use this panel for manual environment variables, execution wrappers, or game client parameters.")))
            .child(v_flex().p_1().gap_2().min_w_0().bg(theme.background).border_1().border_color(theme.border)
                .child(h_flex().flex_wrap().gap_1().children(filters))
                .child(div().px_2().text_xs().text_color(theme.muted_foreground).child("EXECUTION ORDER: [ENV] > [WRAPPERS] > %command% > [ARGS]")))
            .child(v_flex().min_w_0().bg(theme.background).border_1().border_color(theme.border).font_family(theme.mono_font_family.clone())
                .child(h_flex().gap_2().px_3().py_2().text_xs().text_color(theme.muted_foreground).bg(theme.muted)
                    .child(div().w(px(82.)).flex_shrink_0().child("TYPE"))
                    .child(div().flex_1().min_w_0().child("IDENTIFIER / TARGET"))
                    .child(div().flex_1().min_w_0().child("VALUE / PARAMETERS"))
                    .child(div().w(px(64.)).flex_shrink_0().child("ACTIONS")))
                .children(entries)
                .when(empty, |this| this.child(div().p_3().text_sm().text_color(theme.muted_foreground).child("No manual overrides in this category. Choose a kind below to add one."))))
            .when(!available, |this| this.child(div().text_sm().text_color(theme.muted_foreground).child("Editing is unavailable while an operation is in progress or retained launch text requires correction.")))
            .child(self.render_override_form(cx))
    }
}
fn entries_id(id: RowId) -> usize {
    id.index.saturating_mul(3).saturating_add(match id.kind {
        OverrideKind::Env => 0,
        OverrideKind::Wrapper => 1,
        OverrideKind::Argument => 2,
    })
}
