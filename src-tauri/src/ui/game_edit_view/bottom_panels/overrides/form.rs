use super::*;
use gpui::{App, DismissEvent, Focusable, RenderOnce};
use gpui_component::{
    menu::{PopupMenu, PopupMenuItem},
    popover::Popover,
};

impl GameEditView {
    pub(in crate::ui::game_edit_view) fn render_override_form(
        &self,
        cx: &Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        let available = self.bottom_available(cx);
        let selected = self.bottom.add_kind;
        let handlers = OverrideKind::ALL.map(|kind| {
            Rc::new(cx.listener(move |this, _: &gpui::ClickEvent, window, cx| {
                if !this.bottom_available(cx) {
                    return;
                }
                this.bottom.add_kind = kind;
                this.bottom.draft_error = None;
                if let Some(key) = &this.bottom.key {
                    key.update(cx, |state, cx| state.focus(window, cx));
                }
                cx.notify();
            }))
        });
        let selector = KeyboardDropdown {
            trigger: Button::new("override-kind")
                .w_full()
                .label(selected.label())
                .child(glyph(Glyph::Chevron, theme.foreground))
                .tab_stop(available)
                .disabled(!available),
            builder: Rc::new(move |menu, _, _| {
                handlers
                    .iter()
                    .enumerate()
                    .fold(menu, |menu, (index, handler)| {
                        let kind = OverrideKind::ALL[index];
                        let handler = handler.clone();
                        menu.item(
                            PopupMenuItem::new(format!(
                                "{} {}",
                                if selected == kind { ">" } else { "" },
                                kind.label()
                            ))
                            .on_click(move |event, window, cx| handler(event, window, cx)),
                        )
                    })
            }),
        };
        v_flex().min_w_0().p_3().gap_3().bg(theme.muted).border_1().border_color(theme.border)
            .child(h_flex().flex_wrap().gap_2().child(glyph(Glyph::Plus, theme.primary))
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child("ADD CUSTOM PARAMETER OR OVERRIDE")))
            .child(div().text_xs().text_color(theme.muted_foreground).child("One literal token per field; quote whitespace. Empty environment values are allowed."))
            .child(h_flex().flex_wrap().items_end().gap_2()
                .child(v_flex().w(px(180.)).flex_shrink_0().gap_1().child(div().text_xs().child("KIND")).child(selector))
                .when_some(self.bottom.key.clone(), |this, key| this.child(v_flex().flex_1().min_w(px(180.)).gap_1().child(div().text_xs().child("KEY / COMMAND / ARGUMENT")).child(Input::new(&key).disabled(!available))))
                .when_some(self.bottom.value.clone(), |this, value| this.child(v_flex().flex_1().min_w(px(180.)).gap_1().child(div().text_xs().child("VALUE / PARAMETERS")).child(Input::new(&value).disabled(!available))))
                .child(Button::new("add-override").child(glyph(Glyph::Plus, theme.primary_foreground)).label("ADD OVERRIDE").with_variant(ButtonVariant::Primary).disabled(!available)
                    .on_click(cx.listener(|this, _, window, cx| this.add_override(window, cx)))))
            .when_some(self.bottom.draft_error.clone(), |this, error| this.child(div().text_sm().text_color(theme.foreground).child(error)))
    }
}

#[derive(gpui::IntoElement)]
struct KeyboardDropdown {
    trigger: Button,
    builder: Rc<dyn Fn(PopupMenu, &mut Window, &mut Context<PopupMenu>) -> PopupMenu>,
}

impl RenderOnce for KeyboardDropdown {
    fn render(mut self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let trigger_style = self.trigger.style().clone();
        let open = window.use_keyed_state("override-kind-open", cx, |_, _| false);
        let is_open = *open.read(cx);
        let keyboard_open = open.clone();
        let builder = self.builder;

        Popover::new("override-kind-popover")
            .appearance(false)
            .overlay_closable(false)
            .open(is_open)
            .on_open_change(move |is_open, _, cx| {
                open.update(cx, |state, cx| {
                    *state = *is_open;
                    cx.notify();
                });
            })
            .trigger(self.trigger.on_click(move |event, _, cx| {
                if event.is_keyboard() {
                    keyboard_open.update(cx, |state, cx| {
                        *state = true;
                        cx.notify();
                    });
                }
            }))
            .trigger_style(trigger_style)
            .content(move |_, window, cx| {
                let builder = builder.clone();
                let popover = cx.entity();
                let menu = window.use_keyed_state("override-kind-menu", cx, move |window, cx| {
                    let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
                        builder(menu, window, cx)
                    });
                    menu.focus_handle(cx).focus(window);
                    window
                        .subscribe(&menu, cx, move |_, _: &DismissEvent, window, cx| {
                            popover.update(cx, |state, cx| state.dismiss(window, cx));
                        })
                        .detach();
                    menu
                });
                menu.read(cx).clone()
            })
    }
}
