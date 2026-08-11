use crate::ui::state::{GamesStore, LoadState, PerformanceStore};
use gpui::{
    Context, ElementId, Entity, Render, ScrollHandle, SharedString, Subscription,
    UniformListScrollHandle, Window, div, prelude::*, px, uniform_list,
};
use gpui_component::{
    ActiveTheme,
    button::{Button, ButtonVariant, ButtonVariants},
    chart::LineChart,
    scroll::Scrollbar,
};
use protonbuddy_lib::models::{Change, PerformanceEntry};

/// Fixed layout columns for the history table (px).
const COL_TIME: f32 = 150.0;
const COL_FPS: f32 = 80.0;
const CHART_HEIGHT: f32 = 200.0;
const SELECTOR_WIDTH: f32 = 220.0;

/// Per-game performance data loaded from the store.
enum DataState {
    Loading,
    Loaded {
        entries: Vec<PerformanceEntry>,
        changes: Vec<Change>,
    },
    Error(String),
}

/// The currently selected game (id as stored in the games scan).
struct SelectedGame {
    id: String,
    name: String,
}

/// One point on the FPS-over-time chart.
struct FpsPoint {
    label: SharedString,
    fps: f64,
}

pub struct PerformanceView {
    pub games_store: Entity<GamesStore>,
    selected_game: Option<SelectedGame>,
    data: Option<DataState>,
    games_scroll: ScrollHandle,
    history_scroll: UniformListScrollHandle,
    _subscription: Subscription,
}

impl PerformanceView {
    pub fn new(games_store: Entity<GamesStore>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&games_store, |_, _, cx| cx.notify());
        Self {
            games_store,
            selected_game: None,
            data: None,
            games_scroll: ScrollHandle::new(),
            history_scroll: UniformListScrollHandle::new(),
            _subscription: subscription,
        }
    }

    /// Select a game and load its performance history on the background executor.
    fn select_game(&mut self, game_id: String, name: String, cx: &mut Context<Self>) {
        self.selected_game = Some(SelectedGame {
            id: game_id.clone(),
            name,
        });
        self.history_scroll = UniformListScrollHandle::new();

        let Ok(id) = game_id.parse::<u32>() else {
            self.data = Some(DataState::Error(format!("Invalid game id: {game_id}")));
            cx.notify();
            return;
        };

        self.data = Some(DataState::Loading);
        cx.notify();

        let this = cx.weak_entity();
        cx.spawn(async move |_, cx| {
            let result = cx
                .background_executor()
                .spawn(async move {
                    let entries = PerformanceStore::history(id);
                    let changes = PerformanceStore::track_changes(id);
                    (entries, changes)
                })
                .await;

            this.update(cx, |view, cx| {
                let (entries, changes) = result;
                view.data = Some(match entries {
                    Ok(entries) => DataState::Loaded {
                        entries,
                        changes: changes.unwrap_or_default(),
                    },
                    Err(e) => DataState::Error(e),
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn rescan_games(&mut self, cx: &mut Context<Self>) {
        self.games_store.update(cx, |store, cx| {
            store.load(true, cx).detach();
        });
    }

    fn render_selector(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let selected_id = self.selected_game.as_ref().map(|g| g.id.as_str());

        let (rows, status): (Vec<(String, String, bool)>, Option<String>) = {
            let store = self.games_store.read(cx);
            match &store.state {
                LoadState::Idle => (
                    Vec::new(),
                    Some("Games have not been scanned yet.".to_string()),
                ),
                LoadState::Loading => (Vec::new(), Some("Loading games...".to_string())),
                LoadState::Error(e) => (Vec::new(), Some(format!("Scan failed: {e}"))),
                LoadState::Loaded(games) => {
                    if games.is_empty() {
                        (Vec::new(), Some("No games found.".to_string()))
                    } else {
                        (
                            games
                                .iter()
                                .map(|g| {
                                    (
                                        g.id.clone(),
                                        g.name.clone(),
                                        selected_id == Some(g.id.as_str()),
                                    )
                                })
                                .collect(),
                            None,
                        )
                    }
                }
            }
        };

        let list = div()
            .id("perf-game-list")
            .flex_1()
            .w_full()
            .overflow_y_scroll()
            .track_scroll(&self.games_scroll)
            .p_2()
            .flex()
            .flex_col()
            .gap_1()
            .children(rows.into_iter().map(|(id, name, selected)| {
                let click_id = id.clone();
                let click_name = name.clone();
                div()
                    .id(ElementId::Name(SharedString::from(format!("perf-game-{id}"))))
                    .w_full()
                    .px_2()
                    .py_1p5()
                    .rounded_sm()
                    .cursor_pointer()
                    .text_sm()
                    .whitespace_nowrap()
                    .truncate()
                    .when(selected, |d| {
                        d.bg(theme.list_active)
                            .border_1()
                            .border_color(theme.list_active_border)
                    })
                    .hover(|d| d.bg(theme.list_hover))
                    .child(name)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select_game(click_id.clone(), click_name.clone(), cx);
                    }))
            }))
            .children(status.map(|msg| {
                div()
                    .p_2()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(msg)
            }));

        div()
            .w(px(SELECTOR_WIDTH))
            .h_full()
            .flex_shrink_0()
            .bg(theme.sidebar)
            .border_r_1()
            .border_color(theme.border)
            .flex()
            .flex_col()
            .child(
                div()
                    .px_3()
                    .py_2()
                    .text_xs()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(theme.sidebar_foreground)
                    .child("GAMES"),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(list)
                    .child(Scrollbar::vertical(&self.games_scroll)),
            )
            .child(
                div()
                    .p_2()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        Button::new("perf-rescan")
                            .label("Rescan Games")
                            .with_variant(ButtonVariant::Secondary)
                            .w_full()
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.rescan_games(cx);
                            })),
                    ),
            )
    }

    fn render_centered_message(
        &self,
        title: impl Into<SharedString>,
        subtitle: Option<SharedString>,
        is_error: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .text_color(if is_error {
                        theme.danger
                    } else {
                        theme.foreground
                    })
                    .child(title.into()),
            )
            .children(subtitle.map(|s| {
                div().text_xs().text_color(theme.muted_foreground).child(s)
            }))
    }

    fn render_changes(&self, changes: &[Change], cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child("Changes Detected"),
            )
            .when(changes.is_empty(), |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child("No significant changes between sessions."),
                )
            })
            .children(changes.iter().map(|change| {
                let (label, color) = match change {
                    Change::Regression(delta) => {
                        (format!("Regression {delta:.1} fps"), theme.danger)
                    }
                    Change::Improvement(delta) => {
                        (format!("Improvement +{delta:.1} fps"), theme.success)
                    }
                };
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .child(div().size(px(8.)).rounded_full().bg(color))
                    .child(div().text_sm().text_color(color).child(label))
            }))
    }

    fn render_history_table(&self, entry_count: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let row_border = theme.table_row_border;
        let row_even = theme.table_even;
        let muted = theme.muted_foreground;

        let header_cell = |label: &'static str, width: Option<f32>| {
            let cell = div()
                .px_2()
                .py_1()
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(theme.table_head_foreground)
                .whitespace_nowrap()
                .truncate()
                .child(label);
            match width {
                Some(w) => cell.w(px(w)).flex_shrink_0(),
                None => cell.flex_1().min_w(px(0.)),
            }
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .border_1()
            .border_color(theme.border)
            .rounded_md()
            .overflow_hidden()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .w_full()
                    .bg(theme.table_head)
                    .border_b_1()
                    .border_color(row_border)
                    .child(header_cell("TIMESTAMP", Some(COL_TIME)))
                    .child(header_cell("FPS AVG", Some(COL_FPS)))
                    .child(header_cell("PARAMS", None))
                    .child(header_cell("NOTES", None)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(0.))
                    .child(
                        uniform_list(
                            "perf-history-list",
                            entry_count,
                            cx.processor(move |this, range: std::ops::Range<usize>, _, _| {
                                let mut rows = Vec::with_capacity(range.end - range.start);
                                let Some(DataState::Loaded { entries, .. }) = &this.data else {
                                    return rows;
                                };
                                for i in range {
                                    let Some(entry) = entries.get(i) else {
                                        continue;
                                    };
                                    let text_cell = |text: SharedString, width: Option<f32>, dim: bool| {
                                        let cell = div()
                                            .px_2()
                                            .whitespace_nowrap()
                                            .truncate()
                                            .when(dim, |d| d.text_color(muted))
                                            .child(text);
                                        match width {
                                            Some(w) => cell.w(px(w)).flex_shrink_0(),
                                            None => cell.flex_1().min_w(px(0.)),
                                        }
                                    };
                                    rows.push(
                                        div()
                                            .flex()
                                            .flex_row()
                                            .items_center()
                                            .w_full()
                                            .py_1()
                                            .text_xs()
                                            .border_b_1()
                                            .border_color(row_border)
                                            .when(i % 2 == 1, |d| d.bg(row_even))
                                            .child(text_cell(
                                                format_timestamp(entry.timestamp).into(),
                                                Some(COL_TIME),
                                                false,
                                            ))
                                            .child(text_cell(
                                                format!("{:.1}", entry.fps_avg).into(),
                                                Some(COL_FPS),
                                                false,
                                            ))
                                            .child(text_cell(
                                                if entry.params.is_empty() {
                                                    "-".into()
                                                } else {
                                                    entry.params.clone().into()
                                                },
                                                None,
                                                entry.params.is_empty(),
                                            ))
                                            .child(text_cell(
                                                if entry.notes.is_empty() {
                                                    "-".into()
                                                } else {
                                                    entry.notes.clone().into()
                                                },
                                                None,
                                                true,
                                            )),
                                    );
                                }
                                rows
                            }),
                        )
                        .size_full()
                        .track_scroll(self.history_scroll.clone()),
                    )
                    .child(Scrollbar::vertical(&self.history_scroll)),
            )
    }

    fn render_loaded(
        &self,
        entries: &[PerformanceEntry],
        changes: &[Change],
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let theme = cx.theme();

        if entries.is_empty() {
            return self
                .render_centered_message(
                    "No performance data yet",
                    Some("Recorded FPS sessions for this game will appear here.".into()),
                    false,
                    cx,
                )
                .into_any_element();
        }

        let latest = entries.last().map(|e| e.fps_avg).unwrap_or(0.0);
        let avg = entries.iter().map(|e| e.fps_avg).sum::<f64>() / entries.len() as f64;

        let points: Vec<FpsPoint> = entries
            .iter()
            .enumerate()
            .map(|(i, e)| FpsPoint {
                label: SharedString::from(format!("{}", i + 1)),
                fps: e.fps_avg,
            })
            .collect();
        let tick_margin = (points.len() / 8).max(1);

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .gap_4()
            .child(
                div()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(format!(
                        "{} sessions | latest {:.1} fps | average {:.1} fps",
                        entries.len(),
                        latest,
                        avg
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .font_weight(gpui::FontWeight::SEMIBOLD)
                            .child("FPS Over Time"),
                    )
                    .child(
                        div()
                            .w_full()
                            .h(px(CHART_HEIGHT))
                            .border_1()
                            .border_color(theme.border)
                            .rounded_md()
                            .p_2()
                            .child(
                                LineChart::new(points)
                                    .x(|p| p.label.clone())
                                    .y(|p| p.fps)
                                    .linear()
                                    .dot()
                                    .stroke(theme.chart_2)
                                    .tick_margin(tick_margin),
                            ),
                    ),
            )
            .child(self.render_changes(changes, cx))
            .child(
                div()
                    .text_sm()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child("Session History"),
            )
            .child(self.render_history_table(entries.len(), cx))
            .into_any_element()
    }

    fn render_content(&self, cx: &mut Context<Self>) -> impl IntoElement {
        match &self.data {
            None => self
                .render_centered_message(
                    "Select a game to view its performance history",
                    None,
                    false,
                    cx,
                )
                .into_any_element(),
            Some(DataState::Loading) => self
                .render_centered_message("Loading performance data...", None, false, cx)
                .into_any_element(),
            Some(DataState::Error(e)) => self
                .render_centered_message(
                    "Failed to load performance data",
                    Some(e.clone().into()),
                    true,
                    cx,
                )
                .into_any_element(),
            Some(DataState::Loaded { entries, changes }) => {
                self.render_loaded(entries, changes, cx).into_any_element()
            }
        }
    }
}

impl Render for PerformanceView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let muted_fg = cx.theme().muted_foreground;
        let subtitle: SharedString = match &self.selected_game {
            Some(game) => format!("Game: {}", game.name).into(),
            None => "No game selected".into(),
        };

        div()
            .size_full()
            .flex()
            .flex_row()
            .child(self.render_selector(cx))
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.))
                    .h_full()
                    .p_4()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .child(
                        div()
                            .text_xl()
                            .font_weight(gpui::FontWeight::BOLD)
                            .child("Performance"),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(muted_fg)
                            .child(subtitle),
                    )
                    .child(self.render_content(cx)),
            )
    }
}

/// Format a unix timestamp (seconds) as `YYYY-MM-DD HH:MM` in UTC.
fn format_timestamp(ts: i64) -> String {
    // Civil calendar conversion from days since epoch (Howard Hinnant's algorithm).
    let days = ts.div_euclid(86_400);
    let secs = ts.rem_euclid(86_400);
    let hour = secs / 3_600;
    let minute = (secs % 3_600) / 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };

    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}
