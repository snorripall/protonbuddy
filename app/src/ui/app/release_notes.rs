use super::AppView;
use crate::ui::release_notes::ReleaseNotesView;
use gpui::{Context, Window, div, prelude::*, px, rgb};
use gpui_component::WindowExt;

/// Opaque panel fill so dialog copy stays readable over the 85% black scrim.
fn dialog_panel_bg() -> gpui::Hsla {
    rgb(0x1a1b1f).into()
}

impl AppView {
    pub(super) fn open_release_notes_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let notes = cx.new(|cx| {
            let view = ReleaseNotesView::new(cx);
            ReleaseNotesView::load_async(cx);
            view
        });

        window.defer(cx, move |window, cx| {
            window.open_dialog(cx, move |dialog, _, _cx| {
                dialog
                    .title("Release notes")
                    .bg(dialog_panel_bg())
                    .w(px(820.))
                    .px_4()
                    .pt_4()
                    .pb_0()
                    .close_button(true)
                    .overlay_closable(true)
                    .keyboard(true)
                    .child(div().w_full().child(notes.clone()))
            });
        });
    }
}
