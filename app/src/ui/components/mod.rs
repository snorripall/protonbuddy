//! Shared UI chrome extracted from repeated GPUI patterns.
//!
//! ## Dialogs
//! Prefer [`dialog::style_dialog`] / [`dialog::style_dialog_w`] over hand-rolling
//! `.bg(...)` + `.keyboard(false)` on every `window.open_dialog`. Content still
//! comes from the call site; confirm/alert/custom footers stay on the
//! gpui-component [`Dialog`](gpui_component::dialog::Dialog).
//!
//! Host the dialog layer with [`dialog::dialog_layer_host`] in the app shell
//! (already done in `AppView`) so the 85% scrim and hit-testing stay consistent.
//!
//! ## Page chrome
//! Use [`chrome::page_header`] for the shared 64px mono title row (nav brand,
//! Games Library, Settings, Release Notes). Compose extra children
//! (`justify_between`, actions) on the returned `Div`.

mod chrome;
mod dialog;

// Re-exports are the public component API; not every symbol is used inside this crate yet.
#[allow(unused_imports)]
pub use chrome::{bordered_panel, page_header, page_header_title, PAGE_HEADER_HEIGHT};
#[allow(unused_imports)]
pub use dialog::{
    dialog_body, dialog_layer_host, dialog_panel_bg, dialog_scrim, style_dialog, style_dialog_w,
    DIALOG_WIDTH_COMFORTABLE, DIALOG_WIDTH_STANDARD, DIALOG_WIDTH_WIDE,
};
