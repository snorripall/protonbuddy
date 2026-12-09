//! Shared page chrome: 64px header row and bordered info panels.

use gpui::{App, Div, FontWeight, IntoElement, ParentElement, Styled, div, px};
use gpui_component::ActiveTheme;

/// Shared content/nav chrome header height (nav brand, Games Library, Settings, …).
pub const PAGE_HEADER_HEIGHT: f32 = 64.;

/// Shared 64px mono title row (bottom border, `text_lg` + semibold).
///
/// Compose extra layout on the returned `Div` (`justify_between`, `gap_2`,
/// action children). For a title-only header, prefer [`page_header_title`].
pub fn page_header(cx: &App) -> Div {
    div()
        .h(px(PAGE_HEADER_HEIGHT))
        .px_4()
        .flex()
        .items_center()
        .flex_shrink_0()
        .border_b_1()
        .border_color(cx.theme().border)
        .font_family(cx.theme().mono_font_family.clone())
        .text_lg()
        .font_weight(FontWeight::SEMIBOLD)
}

/// Title-only page header (`SETTINGS`, `RELEASE NOTES`, …).
pub fn page_header_title(title: impl IntoElement, cx: &App) -> Div {
    page_header(cx).child(title)
}

/// Bordered info panel (library cards, conflict option blocks, etc.).
pub fn bordered_panel(cx: &App) -> Div {
    div()
        .p_4()
        .border_1()
        .border_color(cx.theme().border)
        .bg(cx.theme().group_box)
        .flex()
        .flex_col()
        .gap_1()
}
