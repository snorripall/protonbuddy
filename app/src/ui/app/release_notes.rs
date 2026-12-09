use super::{AppView, Route};
use crate::ui::release_notes::ReleaseNotesView;
use gpui::{Context, Window};
use protonbuddy_lib::release_notes::{load_catalog, normalize_release_version};

impl AppView {
    /// Open the in-app catalog as a full content-area view (newest selected).
    pub(super) fn open_release_notes(&mut self, cx: &mut Context<Self>) {
        self.open_release_notes_focused(None, cx);
    }

    /// Open notes for a GitHub tag when that version is in the bundled catalog.
    ///
    /// Returns `false` when the tag is missing (typical for a newer remote release
    /// than this build ships notes for) so the caller can fall back to `release_url`.
    pub(super) fn try_open_release_notes_for_tag(
        &mut self,
        tag: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let version = normalize_release_version(tag);
        if !load_catalog().contains_version(&version) {
            return false;
        }
        self.open_release_notes_focused(Some(version), cx);
        true
    }

    fn open_release_notes_focused(
        &mut self,
        focus_version: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let notes = self.release_notes_view.clone();
        notes.update(cx, |view, cx| {
            ReleaseNotesView::load_async(cx);
            match focus_version {
                Some(version) => view.focus_version(version, cx),
                // Settings / default open always lands on newest, even if the
                // long-lived view still had an older sidebar selection.
                None => view.focus_newest(cx),
            }
            cx.notify();
        });
        self.navigate(Route::ReleaseNotes, cx);
    }
}
