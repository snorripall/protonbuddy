use super::AppView;
use crate::ui::release_notes::ReleaseNotesView;
use gpui::{Context, Window, div, prelude::*, px, rgb};
use gpui_component::WindowExt;
use protonbuddy_lib::release_notes::{load_catalog, normalize_release_version};

/// Opaque panel fill so dialog copy stays readable over the 85% black scrim.
fn dialog_panel_bg() -> gpui::Hsla {
    rgb(0x1a1b1f).into()
}

impl AppView {
    /// Open the in-app catalog (newest release selected).
    pub(super) fn open_release_notes_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.open_release_notes_dialog_focused(None, window, cx);
    }

    /// Open notes for a GitHub tag when that version is in the bundled catalog.
    ///
    /// Returns `false` when the tag is missing (typical for a newer remote release
    /// than this build ships notes for) so the caller can fall back to `release_url`.
    pub(super) fn try_open_release_notes_for_tag(
        &mut self,
        tag: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let version = normalize_release_version(tag);
        if !load_catalog().contains_version(&version) {
            return false;
        }
        self.open_release_notes_dialog_focused(Some(version), window, cx);
        true
    }

    fn open_release_notes_dialog_focused(
        &mut self,
        focus_version: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let notes = cx.new(|cx| {
            let mut view = ReleaseNotesView::new(cx);
            if let Some(version) = focus_version.clone() {
                view.focus_version(version, cx);
            }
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
