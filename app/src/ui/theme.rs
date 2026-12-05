use gpui::{App, Window, hsla, px, rgb};
use gpui_component::theme::{Theme, ThemeMode};

/// Design-01's native palette. Apply after mode changes because those reload
/// gpui-component's defaults; settings persistence remains the mode authority.
pub fn apply(mode: ThemeMode, window: &mut Window, cx: &mut App) {
    Theme::change(mode, Some(window), cx);
    let theme = Theme::global_mut(cx);
    // Emerald matches site + crisp pixel-heart brand (border #00ff9d / fill #00663f).
    let (canvas, well, panel, elevated, border, ink, muted, green, cyan) = match mode {
        ThemeMode::Dark => (
            0x101114, 0x0b0d0f, 0x1a1b1f, 0x25272b, 0x303338, 0xe3e2e6, 0xb9cbbc, 0x00ff9d,
            0x00e5ff,
        ),
        ThemeMode::Light => (
            0xf0f2f1, 0xe6eae8, 0xffffff, 0xe0e6e3, 0xc4cec8, 0x17221d, 0x4d6256, 0x006d40,
            0x006b7a,
        ),
    };
    theme.background = rgb(canvas).into();
    theme.foreground = rgb(ink).into();
    theme.border = rgb(border).into();
    theme.muted = rgb(elevated).into();
    theme.muted_foreground = rgb(muted).into();
    theme.sidebar = rgb(well).into();
    theme.sidebar_foreground = rgb(muted).into();
    theme.sidebar_border = rgb(border).into();
    theme.sidebar_accent = rgb(elevated).into();
    theme.sidebar_accent_foreground = rgb(green).into();
    theme.primary = rgb(green).into();
    theme.primary_foreground = rgb(match mode {
        ThemeMode::Dark => 0x002110,
        ThemeMode::Light => 0xffffff,
    })
    .into();
    theme.primary_hover = rgb(match mode {
        ThemeMode::Dark => 0x56ffa8,
        ThemeMode::Light => 0x00522f,
    })
    .into();
    theme.primary_active = theme.primary_hover;
    theme.warning = rgb(match mode {
        ThemeMode::Dark => 0xffb300,
        ThemeMode::Light => 0x8a5200,
    })
    .into();
    theme.warning_foreground = rgb(match mode {
        ThemeMode::Dark => 0x281900,
        ThemeMode::Light => 0xffffff,
    })
    .into();
    theme.warning_hover = theme.warning;
    theme.warning_active = theme.warning;
    theme.secondary = rgb(elevated).into();
    theme.secondary_foreground = rgb(ink).into();
    theme.secondary_hover = rgb(border).into();
    theme.secondary_active = theme.secondary_hover;
    theme.accent = rgb(elevated).into();
    theme.accent_foreground = rgb(cyan).into();
    theme.ring = rgb(green).into();
    theme.caret = rgb(green).into();
    theme.input = rgb(border).into();
    theme.popover = rgb(panel).into();
    theme.popover_foreground = rgb(ink).into();
    theme.group_box = rgb(panel).into();
    theme.group_box_foreground = rgb(ink).into();
    theme.list = rgb(panel).into();
    theme.list_hover = rgb(elevated).into();
    theme.list_active = rgb(elevated).into();
    theme.list_active_border = rgb(border).into();
    theme.table = rgb(panel).into();
    theme.table_head = rgb(well).into();
    theme.table_head_foreground = rgb(muted).into();
    theme.table_row_border = rgb(border).into();
    theme.tab_bar = rgb(well).into();
    theme.tab = rgb(well).into();
    theme.tab_foreground = rgb(muted).into();
    theme.tab_active = rgb(elevated).into();
    theme.tab_active_foreground = rgb(green).into();
    theme.switch = rgb(border).into();
    theme.switch_thumb = rgb(muted).into();
    theme.slider_bar = rgb(green).into();
    theme.slider_thumb = rgb(ink).into();
    theme.scrollbar = rgb(canvas).into();
    theme.scrollbar_thumb = rgb(border).into();
    theme.scrollbar_thumb_hover = rgb(muted).into();
    theme.title_bar = rgb(well).into();
    theme.title_bar_border = rgb(border).into();
    theme.font_family = "Noto Sans".into();
    theme.mono_font_family = "DejaVu Sans Mono".into();
    theme.font_size = px(14.);
    theme.mono_font_size = px(13.);
    theme.radius = px(0.);
    theme.radius_lg = px(0.);
    theme.shadow = false;
    theme.tile_shadow = false;
    // Confirm dialogs are hosted in AppView's absolute dialog layer, which
    // paints the 85% black scrim. Keep gpui-component's own overlay clear so
    // the two layers do not stack to near-opaque black.
    theme.overlay = hsla(0., 0., 0., 0.);
    window.refresh();
}
