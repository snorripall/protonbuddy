//! Full-window Release notes view (version sidebar + categorized changelog).
use gpui::{
    Context, FontWeight, MouseButton, Render, ScrollHandle, SharedString, Window, div, prelude::*,
    px, rgb,
};
use gpui_component::{ActiveTheme, scroll::Scrollbar};
use protonbuddy_lib::release_notes::{
    NoteCategory, ReleaseCatalog, ReleaseEntry, format_month_year, format_short_date, load_catalog,
    month_key,
};

const SIDEBAR_WIDTH: f32 = 180.0;

enum SidebarRow {
    Month(SharedString),
    Version {
        version: SharedString,
        selected: bool,
    },
}

/// Interactive two-pane release notes body filling the main content area.
pub struct ReleaseNotesView {
    catalog: ReleaseCatalog,
    selected: Option<String>,
    sidebar_scroll: ScrollHandle,
    content_scroll: ScrollHandle,
}

impl ReleaseNotesView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let catalog = load_catalog();
        let selected = catalog.releases.first().map(|r| r.version.clone());
        let _ = cx;
        Self {
            catalog,
            selected,
            sidebar_scroll: ScrollHandle::new(),
            content_scroll: ScrollHandle::new(),
        }
    }

    pub fn focus_version(&mut self, version: String, cx: &mut Context<Self>) {
        self.select_version(version, cx);
    }

    /// Select the newest catalog entry (documented default when opening from Settings).
    pub fn focus_newest(&mut self, cx: &mut Context<Self>) {
        match self.catalog.releases.first().map(|r| r.version.clone()) {
            Some(version) => self.select_version(version, cx),
            None => {
                self.selected = None;
                cx.notify();
            }
        }
    }

    pub fn load_async(cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let catalog = cx
                .background_executor()
                .spawn(async move { load_catalog() })
                .await;
            let _ = this.update(cx, |view, cx| {
                let keep = view
                    .selected
                    .clone()
                    .filter(|v| catalog.releases.iter().any(|r| &r.version == v));
                view.selected =
                    keep.or_else(|| catalog.releases.first().map(|r| r.version.clone()));
                view.catalog = catalog;
                if let Some(version) = view.selected.clone() {
                    view.scroll_content_to_version(&version);
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn select_version(&mut self, version: String, cx: &mut Context<Self>) {
        self.selected = Some(version.clone());
        self.scroll_content_to_version(&version);
        cx.notify();
    }

    fn scroll_content_to_version(&self, version: &str) {
        let Some(release_idx) = self
            .catalog
            .releases
            .iter()
            .position(|r| r.version == version)
        else {
            return;
        };
        if release_idx == 0 {
            self.content_scroll.set_offset(gpui::point(px(0.), px(0.)));
            return;
        }
        self.content_scroll.scroll_to_top_of_item(release_idx);
    }

    fn sidebar_rows(&self) -> Vec<SidebarRow> {
        let mut rows = Vec::new();
        let mut last_month = String::new();
        for release in &self.catalog.releases {
            let key = month_key(&release.date);
            if key != last_month {
                rows.push(SidebarRow::Month(format_month_year(&release.date).into()));
                last_month = key;
            }
            rows.push(SidebarRow::Version {
                version: release.version.clone().into(),
                selected: self.selected.as_deref() == Some(release.version.as_str()),
            });
        }
        rows
    }
}

impl Render for ReleaseNotesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let rows = self.sidebar_rows();
        let feedback_url = self.catalog.feedback_url.clone();
        let feedback_label = self
            .catalog
            .feedback_label
            .clone()
            .unwrap_or_else(|| "Report a bug, request a feature, or share a thought.".into());

        // Same fill as the notes pane — no darker sidebar well under RELEASE NOTES.
        let sidebar = div()
            .id("release-notes-sidebar")
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .bg(theme.background)
            .border_r_1()
            .border_color(theme.border)
            .relative()
            .child(
                div()
                    .id("release-notes-sidebar-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.sidebar_scroll)
                    .px_2()
                    .py_2()
                    .children(rows.into_iter().map(|row| match row {
                        SidebarRow::Month(label) => div()
                            .pt_3()
                            .pb_1()
                            .px_3()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(theme.muted_foreground)
                            .child(label)
                            .into_any_element(),
                        SidebarRow::Version { version, selected } => {
                            let click_version = version.to_string();
                            div()
                                .id(SharedString::from(format!("release-notes-ver-{version}")))
                                .w_full()
                                .px_3()
                                .py_2()
                                .cursor_pointer()
                                .when(selected, |d| {
                                    d.bg(theme.list_active)
                                        .border_l_2()
                                        .border_color(theme.primary)
                                })
                                .hover(|d| d.bg(theme.list_hover))
                                .child(
                                    div()
                                        .text_sm()
                                        .font_family(theme.mono_font_family.clone())
                                        .text_color(if selected {
                                            theme.primary
                                        } else {
                                            theme.muted_foreground
                                        })
                                        .child(version),
                                )
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |this, _, _, cx| {
                                        this.select_version(click_version.clone(), cx);
                                    }),
                                )
                                .into_any_element()
                        }
                    })),
            )
            .child(Scrollbar::vertical(&self.sidebar_scroll));

        let content = div()
            .id("release-notes-content")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .when_some(feedback_url.clone(), |this, url| {
                this.child(
                    div()
                        .px_4()
                        .pt_3()
                        .pb_2()
                        .flex_shrink_0()
                        .border_b_1()
                        .border_color(theme.border)
                        .text_sm()
                        .text_color(theme.primary)
                        .underline()
                        .cursor_pointer()
                        .child(feedback_label.clone())
                        .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                            cx.open_url(&url);
                        }),
                )
            })
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        div()
                            .id("release-notes-content-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.content_scroll)
                            .px_4()
                            .py_3()
                            .flex()
                            .flex_col()
                            .gap_3()
                            .children(self.catalog.releases.iter().enumerate().map(
                                |(idx, release)| {
                                    render_release_block(
                                        release,
                                        idx + 1 < self.catalog.releases.len(),
                                        self.selected.as_deref() == Some(release.version.as_str()),
                                        cx,
                                    )
                                    .into_any_element()
                                },
                            )),
                    )
                    .child(Scrollbar::vertical(&self.content_scroll)),
            );

        div()
            .id("release-notes-page")
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(
                // Same 64px chrome row as the nav brand (PROTON BUDDY) and GAMES LIBRARY.
                div()
                    .h(px(64.))
                    .px_4()
                    .flex()
                    .items_center()
                    .flex_shrink_0()
                    .border_b_1()
                    .border_color(theme.border)
                    .font_family(theme.mono_font_family.clone())
                    .text_lg()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child("RELEASE NOTES"),
            )
            .child(
                div()
                    .flex_1()
                    .min_h(px(0.))
                    .flex()
                    .flex_row()
                    .child(sidebar)
                    .child(content),
            )
    }
}

fn render_release_block(
    release: &ReleaseEntry,
    show_divider: bool,
    selected: bool,
    cx: &Context<ReleaseNotesView>,
) -> impl IntoElement {
    let theme = cx.theme();
    let foreground = theme.foreground;
    let muted = theme.muted_foreground;
    let border = theme.border;
    let primary = theme.primary;
    let list_active = theme.list_active;
    let date = format_short_date(&release.date);
    let categories: Vec<_> = release
        .categories
        .iter()
        .filter(|c| !c.items.is_empty())
        .cloned()
        .collect();

    div()
        .id(SharedString::from(format!(
            "release-notes-block-{}",
            release.version
        )))
        .flex()
        .flex_col()
        .gap_2()
        .when(selected, |d| {
            d.px_2()
                .py_2()
                .bg(list_active)
                .border_l_2()
                .border_color(primary)
        })
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap_2()
                .child(
                    div()
                        .font_family(theme.mono_font_family.clone())
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(foreground)
                        .child(format!("Version {}", release.version)),
                )
                .child(div().text_sm().text_color(muted).child(date)),
        )
        .children(
            categories
                .into_iter()
                .map(|category| render_category(&category, foreground).into_any_element()),
        )
        .when(show_divider, |this| {
            this.child(div().mt_1().h(px(1.)).w_full().bg(border))
        })
}

fn render_category(category: &NoteCategory, foreground: gpui::Hsla) -> impl IntoElement {
    // Deeper fills keep white label text readable; neon accents paint the timeline.
    let pill_fill: gpui::Hsla = rgb(category.kind.pill_fill_rgb()).into();
    let accent: gpui::Hsla = rgb(category.kind.accent_rgb()).into();
    let pill_fg: gpui::Hsla = rgb(0xffffff).into();
    let items = category.items.clone();
    let last = items.len().saturating_sub(1);

    div()
        .flex()
        .flex_row()
        .items_start()
        .gap_2()
        .child(
            div()
                .px_2()
                .py(px(1.))
                .bg(pill_fill)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(pill_fg)
                .child(category.kind.label()),
        )
        .child(div().flex_1().min_w_0().flex().flex_col().children(
            items.into_iter().enumerate().map(|(i, item)| {
                let is_last = i == last;
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .w(px(10.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .mt(px(5.))
                                    .w(px(5.))
                                    .h(px(5.))
                                    .bg(accent)
                                    .flex_shrink_0(),
                            )
                            .when(!is_last, |d| {
                                d.child(div().w(px(1.)).flex_1().min_h(px(10.)).bg(accent))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pb_1()
                            .text_sm()
                            .text_color(foreground)
                            .child(item),
                    )
            }),
        ))
}
