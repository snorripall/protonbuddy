//! In-app Release notes modal (sidebar + categorized changelog).
use gpui::{
    Context, FontWeight, MouseButton, Render, ScrollHandle, SharedString, Window, div, prelude::*,
    px, rgb,
};
use gpui_component::{ActiveTheme, scroll::Scrollbar};
use protonbuddy_lib::release_notes::{
    CategoryKind, NoteCategory, ReleaseCatalog, ReleaseEntry, format_month_year, format_short_date,
    load_catalog, month_key,
};

const SIDEBAR_WIDTH: f32 = 168.0;
const BODY_HEIGHT: f32 = 480.0;

/// Category pill / bullet colors (mockup accents; independent of theme primary).
fn update_accent() -> gpui::Hsla {
    rgb(0x7c6cf0).into()
}

fn bug_fix_accent() -> gpui::Hsla {
    rgb(0xe6b422).into()
}

fn bug_fix_fg() -> gpui::Hsla {
    rgb(0x1a1500).into()
}

fn feedback_link() -> gpui::Hsla {
    rgb(0x4da3ff).into()
}

fn category_accent(kind: CategoryKind) -> gpui::Hsla {
    match kind {
        CategoryKind::Update => update_accent(),
        CategoryKind::BugFix => bug_fix_accent(),
    }
}

fn category_fg(kind: CategoryKind) -> gpui::Hsla {
    match kind {
        CategoryKind::Update => rgb(0xffffff).into(),
        CategoryKind::BugFix => bug_fix_fg(),
    }
}

enum SidebarRow {
    Month(SharedString),
    Version {
        version: SharedString,
        selected: bool,
    },
}

/// Interactive two-pane release notes body hosted inside a Dialog.
pub struct ReleaseNotesView {
    catalog: ReleaseCatalog,
    selected: Option<String>,
    sidebar_scroll: ScrollHandle,
    content_scroll: ScrollHandle,
}

impl ReleaseNotesView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        // Bundled JSON is sync; still leave room for an XDG override without blocking render.
        let catalog = load_catalog();
        let selected = catalog.releases.first().map(|r| r.version.clone());
        let _ = cx; // entity construction only
        Self {
            catalog,
            selected,
            sidebar_scroll: ScrollHandle::new(),
            content_scroll: ScrollHandle::new(),
        }
    }

    /// Select a version (sidebar + scroll the notes pane to that block).
    pub fn focus_version(&mut self, version: String, cx: &mut Context<Self>) {
        self.select_version(version, cx);
    }

    /// Prefer loading on the background executor when opened from the shell.
    pub fn load_async(cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let catalog = cx
                .background_executor()
                .spawn(async move { load_catalog() })
                .await;
            let _ = this.update(cx, |view, cx| {
                if view.selected.is_none() {
                    view.selected = catalog.releases.first().map(|r| r.version.clone());
                }
                view.catalog = catalog;
                // Keep the pinned feedback link visible on first paint / newest.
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

    /// Scroll the notes list (release blocks only; feedback stays pinned above).
    fn scroll_content_to_version(&self, version: &str) {
        let Some(release_idx) = self
            .catalog
            .releases
            .iter()
            .position(|r| r.version == version)
        else {
            return;
        };
        // Newest is already at the top under the sticky feedback link.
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

        let sidebar = div()
            .id("release-notes-sidebar")
            .w(px(SIDEBAR_WIDTH))
            .h_full()
            .flex_shrink_0()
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
                    .py_1()
                    .children(rows.into_iter().map(|row| {
                        match row {
                            SidebarRow::Month(label) => div()
                                .pt_3()
                                .pb_1()
                                .px_2()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(theme.muted_foreground)
                                .child(label)
                                .into_any_element(),
                            SidebarRow::Version { version, selected } => {
                                let click_version = version.to_string();
                                div()
                                    .id(SharedString::from(format!("release-notes-ver-{version}")))
                                    .w_full()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .cursor_pointer()
                                    .when(selected, |d| d.bg(theme.list_active))
                                    .hover(|d| d.bg(theme.list_hover))
                                    .child(
                                        div()
                                            .text_sm()
                                            .text_color(if selected {
                                                theme.foreground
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
            .when_some(feedback_url.clone(), |this, url| {
                this.child(
                    div()
                        .px_4()
                        .pt_2()
                        .pb_1()
                        .flex_shrink_0()
                        .text_sm()
                        .text_color(feedback_link())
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
                            .py_2()
                            .flex()
                            .flex_col()
                            .gap_4()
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
            .id("release-notes-body")
            .w_full()
            .h(px(BODY_HEIGHT))
            .flex()
            .flex_row()
            .min_h(px(0.))
            .child(sidebar)
            .child(content)
    }
}

fn render_release_block(
    release: &ReleaseEntry,
    show_divider: bool,
    selected: bool,
    cx: &Context<ReleaseNotesView>,
) -> impl IntoElement {
    let foreground = cx.theme().foreground;
    let muted = cx.theme().muted_foreground;
    let border = cx.theme().border;
    let list_active = cx.theme().list_active;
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
        .gap_3()
        .when(selected, |d| {
            d.rounded_md().px_2().py_2().mx(-px(8.)).bg(list_active)
        })
        .child(
            div()
                .flex()
                .flex_row()
                .items_baseline()
                .gap_2()
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(foreground)
                        .child(format!("Version {}", release.version)),
                )
                .child(div().text_sm().text_color(muted).child(date)),
        )
        .children(
            categories
                .into_iter()
                .map(|category| render_category(&category, foreground, border).into_any_element()),
        )
        .when(show_divider, |this| {
            this.child(div().mt_2().h(px(1.)).w_full().bg(border))
        })
}

fn render_category(
    category: &NoteCategory,
    foreground: gpui::Hsla,
    border: gpui::Hsla,
) -> impl IntoElement {
    let accent = category_accent(category.kind);
    let pill_fg = category_fg(category.kind);
    let items = category.items.clone();
    let last = items.len().saturating_sub(1);

    div()
        .flex()
        .flex_row()
        .items_start()
        .gap_3()
        .child(
            div()
                .mt_0()
                .px_2()
                .py(px(2.))
                .rounded_full()
                .bg(accent)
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
                            .w(px(12.))
                            .flex()
                            .flex_col()
                            .items_center()
                            .child(
                                div()
                                    .mt(px(6.))
                                    .w(px(6.))
                                    .h(px(6.))
                                    .rounded_full()
                                    .bg(accent)
                                    .flex_shrink_0(),
                            )
                            .when(!is_last, |d| {
                                d.child(div().w(px(1.)).flex_1().min_h(px(12.)).bg(border))
                            }),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .pb_2()
                            .text_sm()
                            .text_color(foreground)
                            .child(item),
                    )
            }),
        ))
}
