//! Shared dialog shell: panel fill, widths, body copy, and app-level scrim host.

use gpui::{
    App, Div, Hsla, InteractiveElement, IntoElement, MouseButton, ParentElement, Styled, div,
    hsla, px,
};
use gpui_component::{ActiveTheme, dialog::Dialog};

/// Default confirm/alert width (matches gpui-component's Dialog default).
pub const DIALOG_WIDTH_STANDARD: f32 = 480.;
/// Multi-paragraph consent / update copy.
pub const DIALOG_WIDTH_COMFORTABLE: f32 = 520.;
/// Conflict comparison and other dense layouts.
pub const DIALOG_WIDTH_WIDE: f32 = 560.;

/// Full-window dialog host scrim (AppView layer; gpui-component overlay stays clear).
pub fn dialog_scrim() -> Hsla {
    hsla(0., 0., 0., 0.85)
}

/// Opaque panel fill so dialog copy stays readable over [`dialog_scrim`].
///
/// Uses `theme.popover` so light/dark both stay correct (do not hardcode dark panel RGB).
pub fn dialog_panel_bg(cx: &App) -> Hsla {
    cx.theme().popover
}

/// Apply shared ProtonBuddy dialog chrome: panel fill + no Escape-to-dismiss.
///
/// Call before `.confirm()` / `.alert()` / a custom `.footer(...)`. Those still
/// own close-button and overlay-closable flags.
pub fn style_dialog(dialog: Dialog, cx: &App) -> Dialog {
    dialog.bg(dialog_panel_bg(cx)).keyboard(false)
}

/// [`style_dialog`] plus an explicit width (`DIALOG_WIDTH_*` helpers).
pub fn style_dialog_w(dialog: Dialog, width: f32, cx: &App) -> Dialog {
    style_dialog(dialog, cx).w(px(width))
}

/// Body paragraph used inside dialogs (`text_sm` copy block).
pub fn dialog_body(text: impl IntoElement) -> Div {
    div().text_sm().child(text)
}

/// Absolute full-window host for `Root::render_dialog_layer`.
///
/// Paints [`dialog_scrim`] and occludes hit-testing so controls under a confirm
/// cannot receive clicks. gpui-component's `theme.overlay` is kept clear in
/// `theme::apply` so the two layers do not stack.
pub fn dialog_layer_host(layer: impl IntoElement) -> impl IntoElement {
    div()
        .id("dialog-layer")
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .occlude()
        .bg(dialog_scrim())
        .on_mouse_down(MouseButton::Left, |_, _, cx| {
            cx.stop_propagation();
        })
        .child(layer)
}
