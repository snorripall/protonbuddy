use std::collections::HashMap;
use std::path::PathBuf;

use crate::ui::state::{GamesStore, LoadState};
use gpui::{
    Context, Entity, FontWeight, ObjectFit, Render, SharedString, Subscription, Window, div, img,
    prelude::*, px,
};
use gpui_component::{
    ActiveTheme, Sizable,
    button::{Button, ButtonVariant, ButtonVariants},
};
use protonbuddy_lib::models::Game;

/// Emitted when the user asks to edit a game.
pub struct OpenGameEdit {
    pub game_id: String,
}

const CARD_WIDTH: f32 = 320.0;
const CARD_HEIGHT: f32 = CARD_WIDTH * 9.0 / 16.0;

/// Fetch state for a game's cover art.
enum CoverState {
    /// A background fetch is in flight.
    Loading,
    /// Cover JPEG cached on disk at this path.
    Ready(PathBuf),
    /// No cover available (404 or network error); show a placeholder.
    Missing,
}

fn covers_dir() -> Option<PathBuf> {
    dirs::data_dir().map(|dir| dir.join("protonbuddy").join("covers"))
}

/// Blocking cover download; must run on the background executor.
/// Returns the on-disk path on success, None on 404/network/IO failure.
fn fetch_cover(appid: &str) -> Option<PathBuf> {
    let dir = covers_dir()?;
    let path = dir.join(format!("{appid}.jpg"));
    if path.exists() {
        return Some(path);
    }
    std::fs::create_dir_all(&dir).ok()?;
    let url = format!("https://steamcdn-a.akamaihd.net/steam/apps/{appid}/library_hero.jpg");
    let response = attohttpc::get(url).send().ok()?;
    if !response.is_success() {
        return None;
    }
    let bytes = response.bytes().ok()?;
    std::fs::write(&path, bytes).ok()?;
    Some(path)
}

pub struct GamesView {
    pub games_store: Entity<GamesStore>,
    covers: HashMap<String, CoverState>,
    _subscriptions: Vec<Subscription>,
}

impl GamesView {
    pub fn new(games_store: Entity<GamesStore>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&games_store, |_this, _store, cx| cx.notify());
        Self {
            games_store,
            covers: HashMap::new(),
            _subscriptions: vec![subscription],
        }
    }

    /// Kick off background cover downloads for games we have not fetched yet.
    fn ensure_covers(&mut self, games: &[Game], cx: &mut Context<Self>) {
        for game in games {
            if self.covers.contains_key(&game.id) {
                continue;
            }
            self.covers.insert(game.id.clone(), CoverState::Loading);

            let appid = game.id.clone();
            let this = cx.weak_entity();
            cx.spawn(async move |_, cx| {
                let fetch_id = appid.clone();
                let result = cx
                    .background_executor()
                    .spawn(async move { fetch_cover(&fetch_id) })
                    .await;
                this.update(cx, |view, cx| {
                    view.covers.insert(
                        appid,
                        match result {
                            Some(path) => CoverState::Ready(path),
                            None => CoverState::Missing,
                        },
                    );
                    cx.notify();
                })
                .ok();
            })
            .detach();
        }
    }

    fn render_game_card(&self, game: &Game, cx: &mut Context<Self>) -> impl IntoElement {
        let (border, accent, muted, muted_foreground, accent_foreground) = {
            let theme = cx.theme();
            (
                theme.border,
                theme.accent,
                theme.muted,
                theme.muted_foreground,
                theme.accent_foreground,
            )
        };

        let game_id = game.id.clone();
        let name = game.name.clone();
        let optimized = game
            .launch_options
            .as_deref()
            .is_some_and(|options| !options.trim().is_empty());

        let placeholder_name = name.clone();
        let cover_content = match self.covers.get(&game.id) {
            Some(CoverState::Ready(path)) => img(path.clone())
                .object_fit(ObjectFit::Cover)
                .size_full()
                .with_fallback(move || {
                    cover_placeholder(&placeholder_name, muted_foreground).into_any_element()
                })
                .into_any_element(),
            _ => cover_placeholder(&name, muted_foreground).into_any_element(),
        };

        let (badge_bg, badge_fg, badge_label) = if optimized {
            (accent, accent_foreground, "Optimized")
        } else {
            (muted, muted_foreground, "Unoptimized")
        };

        let playtime = game
            .playtime_minutes
            .map(|minutes| format!("{minutes} min played"));

        let edit_game_id = game.id.clone();
        div()
            .id(SharedString::from(format!("game-card-{}", game.id)))
            .w(px(CARD_WIDTH))
            .flex()
            .flex_col()
            .border_1()
            .border_color(border)
            .rounded_lg()
            .overflow_hidden()
            .cursor_pointer()
            .hover(|card| card.border_color(accent))
            .on_click(cx.listener(move |_, _, _, cx| {
                cx.emit(OpenGameEdit {
                    game_id: game_id.clone(),
                });
            }))
            .child(
                div()
                    .w_full()
                    .h(px(CARD_HEIGHT))
                    .bg(muted)
                    .relative()
                    .child(cover_content)
                    .child(
                        div()
                            .absolute()
                            .top_2()
                            .left_2()
                            .px_2()
                            .py_0p5()
                            .rounded(px(4.0))
                            .bg(badge_bg)
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(badge_fg)
                            .child(badge_label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .p_3()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .flex_1()
                            .overflow_hidden()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(name),
                            )
                            .children(playtime.map(|text| {
                                div().text_xs().text_color(muted_foreground).child(text)
                            })),
                    )
                    .child(
                        Button::new(SharedString::from(format!("edit-{}", game.id)))
                            .label("Edit")
                            .small()
                            .with_variant(ButtonVariant::Primary)
                            .on_click(cx.listener(move |_, _, _, cx| {
                                cx.emit(OpenGameEdit {
                                    game_id: edit_game_id.clone(),
                                });
                            })),
                    ),
            )
    }

    fn render_message(&self, text: impl Into<String>, cx: &mut Context<Self>) -> impl IntoElement {
        let muted_foreground = cx.theme().muted_foreground;
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .p_4()
            .child(
                div()
                    .text_color(muted_foreground)
                    .child(text.into()),
            )
    }
}

/// Centered tile shown while a cover is loading or when none exists.
fn cover_placeholder(name: &str, foreground: gpui::Hsla) -> impl IntoElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p_4()
        .child(
            div()
                .text_sm()
                .text_color(foreground)
                .child(name.to_string()),
        )
}

impl gpui::EventEmitter<OpenGameEdit> for GamesView {}

impl Render for GamesView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (muted_foreground, danger) = {
            let theme = cx.theme();
            (theme.muted_foreground, theme.danger)
        };

        let state = self.games_store.read(cx).state.clone();

        let subtitle = match &state {
            LoadState::Loaded(games) => {
                format!("Found {} games from Steam libraries.", games.len())
            }
            _ => "List of all games the app has found from Steam libraries.".to_string(),
        };

        let content = match &state {
            LoadState::Idle => self
                .render_message(
                    "Ready to scan. Click Refresh to scan your Steam libraries.",
                    cx,
                )
                .into_any_element(),
            LoadState::Loading => self
                .render_message("Loading games...", cx)
                .into_any_element(),
            LoadState::Error(error) => div()
                .flex_1()
                .flex()
                .items_center()
                .justify_center()
                .p_4()
                .child(
                    div()
                        .text_color(danger)
                        .child(format!("Error loading games: {error}")),
                )
                .into_any_element(),
            LoadState::Loaded(games) if games.is_empty() => self
                .render_message(
                    "No games found. Make sure Steam is installed and games are available.",
                    cx,
                )
                .into_any_element(),
            LoadState::Loaded(games) => {
                self.ensure_covers(games, cx);
                let cards = games
                    .iter()
                    .map(|game| self.render_game_card(game, cx).into_any_element())
                    .collect::<Vec<_>>();
                div()
                    .id("games-grid-scroll")
                    .flex_1()
                    .flex()
                    .flex_wrap()
                    .gap_4()
                    .overflow_y_scroll()
                    .children(cards)
                    .into_any_element()
            }
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .p_4()
            .gap_4()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_start()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xl()
                                    .font_weight(FontWeight::BOLD)
                                    .child("Games"),
                            )
                            .child(
                                div()
                                    .text_sm()
                                    .text_color(muted_foreground)
                                    .child(subtitle),
                            ),
                    )
                    .child(
                        Button::new("refresh-games")
                            .label("Refresh")
                            .with_variant(ButtonVariant::Primary)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.games_store.update(cx, |store, cx| {
                                    store.load(true, cx).detach();
                                });
                            })),
                    ),
            )
            .child(content)
    }
}
