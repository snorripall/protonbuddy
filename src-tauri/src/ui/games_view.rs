use std::collections::HashMap;
use std::path::PathBuf;

use crate::ui::state::{GamesStore, LoadState};
use gpui::{
    Context, Entity, FontWeight, ObjectFit, Render, SharedString, Subscription, Window, div, img,
    prelude::*, px,
};
use gpui_component::{
    ActiveTheme, Disableable, Icon, IconName,
    button::{Button, ButtonVariant, ButtonVariants},
};
use protonbuddy_lib::models::Game;

/// Emitted when the user asks to edit a game.
pub struct OpenGameEdit {
    pub game: Game,
}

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

/// Reject empty/HTML error bodies that would otherwise poison the cover cache.
fn is_usable_image(path: &std::path::Path) -> bool {
    std::fs::metadata(path)
        .ok()
        .is_some_and(|meta| meta.is_file() && meta.len() >= 1024)
}

fn steam_librarycache_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(Some(context)) = protonbuddy_lib::steam::context::SteamContext::current() {
        roots.push(
            context
                .installation
                .root()
                .join("appcache")
                .join("librarycache"),
        );
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data_home = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from);
    for candidate in protonbuddy_lib::steam::context::candidate_paths(
        home.as_deref(),
        data_home.as_deref(),
    ) {
        let cache = candidate.join("appcache").join("librarycache");
        if !roots.iter().any(|existing| existing == &cache) {
            roots.push(cache);
        }
    }
    roots
}

const LIBRARYCACHE_BASENAMES: &[&str] = &[
    "library_hero.jpg",
    "library_hero_2x.jpg",
    "header.jpg",
    "library_600x900.jpg",
];

fn first_usable_cover_in_dir(dir: &std::path::Path) -> Option<PathBuf> {
    for basename in LIBRARYCACHE_BASENAMES {
        let path = dir.join(basename);
        if is_usable_image(&path) {
            return Some(path);
        }
    }
    None
}

/// Prefer Steam's already-downloaded capsule/hero art when present locally.
///
/// Layouts vary by Steam version:
/// - flat: `{appid}_library_hero.jpg`
/// - nested: `{appid}/library_hero.jpg`
/// - hashed: `{appid}/{hash}/library_hero.jpg`
fn find_librarycache_cover(appid: &str) -> Option<PathBuf> {
    for root in steam_librarycache_roots() {
        for basename in LIBRARYCACHE_BASENAMES {
            let flat = root.join(format!("{appid}_{basename}"));
            if is_usable_image(&flat) {
                return Some(flat);
            }
        }

        let app_dir = root.join(appid);
        if let Some(path) = first_usable_cover_in_dir(&app_dir) {
            return Some(path);
        }

        let Ok(entries) = std::fs::read_dir(&app_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir()
                && let Some(cover) = first_usable_cover_in_dir(&path)
            {
                return Some(cover);
            }
        }
    }
    None
}

fn cover_cdn_urls(appid: &str) -> [String; 6] {
    [
        format!("https://cdn.akamai.steamstatic.com/steam/apps/{appid}/library_hero.jpg"),
        format!("https://steamcdn-a.akamaihd.net/steam/apps/{appid}/library_hero.jpg"),
        format!("https://cdn.akamai.steamstatic.com/steam/apps/{appid}/header.jpg"),
        format!("https://steamcdn-a.akamaihd.net/steam/apps/{appid}/header.jpg"),
        format!("https://cdn.akamai.steamstatic.com/steam/apps/{appid}/library_600x900.jpg"),
        format!("https://steamcdn-a.akamaihd.net/steam/apps/{appid}/library_600x900.jpg"),
    ]
}

/// Blocking cover resolve; must run on the background executor.
/// Prefers local Steam librarycache, then Steam CDN fallbacks. Returns None on failure.
fn fetch_cover(appid: &str) -> Option<PathBuf> {
    let dir = covers_dir()?;
    let path = dir.join(format!("{appid}.jpg"));
    if is_usable_image(&path) {
        return Some(path);
    }
    // Drop poisoned zero-byte / HTML error caches so a later fetch can succeed.
    if path.exists() {
        let _ = std::fs::remove_file(&path);
    }
    std::fs::create_dir_all(&dir).ok()?;

    if let Some(local) = find_librarycache_cover(appid)
        && std::fs::copy(&local, &path).is_ok()
        && is_usable_image(&path)
    {
        return Some(path);
    }

    for url in cover_cdn_urls(appid) {
        let Ok(response) = attohttpc::get(&url).send() else {
            continue;
        };
        if !response.is_success() {
            continue;
        }
        let Ok(bytes) = response.bytes() else {
            continue;
        };
        if bytes.len() < 1024 {
            continue;
        }
        if std::fs::write(&path, &bytes).is_ok() && is_usable_image(&path) {
            return Some(path);
        }
    }
    let _ = std::fs::remove_file(&path);
    None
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
            // Steam CDN covers only exist for numeric Steam app ids.
            if game.steam_app_id().is_none() {
                self.covers.insert(game.id.clone(), CoverState::Missing);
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

    fn render_game_card(
        &self,
        game: &Game,
        width: f32,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let (border, accent, muted, muted_foreground, accent_foreground) = {
            let theme = cx.theme();
            (
                theme.border,
                theme.primary,
                theme.group_box,
                theme.muted_foreground,
                theme.primary_foreground,
            )
        };

        let name = game.name.clone();
        let card_game = game.clone();
        let button_game = game.clone();
        let placeholder_name = name.clone();
        let steam_app_id = game.steam_app_id();
        let provider_launch_id = (!game.is_steam_provider()).then(|| game.id.clone());
        let can_launch = steam_app_id.is_some() || provider_launch_id.is_some();
        let launch_tooltip = if game.is_steam_provider() {
            format!("Launch {} in Steam", game.name)
        } else {
            format!("Launch {} via Proton (host)", game.name)
        };

        let optimized = game
            .launch_options
            .as_deref()
            .is_some_and(|options| !options.trim().is_empty());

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
            (accent, accent_foreground, "CONFIGURED")
        } else {
            (muted, muted_foreground, "NEEDS SETUP")
        };

        let playtime = game
            .playtime_minutes
            .map(|minutes| format!("{minutes} min played"));

        div()
            .id(SharedString::from(format!("game-card-{}", game.id)))
            .w(px(width))
            .flex_shrink_0()
            .bg(cx.theme().group_box)
            .flex()
            .flex_col()
            .border_1()
            .border_color(border)
            .overflow_hidden()
            .cursor_pointer()
            .hover(|card| card.border_color(accent))
            .on_click(cx.listener(move |_, _, _, cx| {
                if !card_game.is_steam_provider() {
                    return;
                }
                cx.emit(OpenGameEdit {
                    game: card_game.clone(),
                });
            }))
            .child(
                div()
                    .w_full()
                    .h(px(width * 9. / 16.))
                    .bg(muted)
                    .relative()
                    .child(cover_content)
                    .child(
                        div()
                            .absolute()
                            .top_2()
                            .right_2()
                            .px_2()
                            .py_0p5()
                            .bg(badge_bg)
                            .text_xs()
                            .font_family(cx.theme().mono_font_family.clone())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(badge_fg)
                            .child(badge_label),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .h(px(144.))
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
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .text_lg()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(name),
                            )
                            .children(playtime.map(|text| {
                                div().text_xs().text_color(muted_foreground).child(text)
                            }))
                            .child(
                                div().text_xs().text_color(muted_foreground).child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap_1()
                                        .child(
                                            div().flex().child(
                                                gpui_component::tag::Tag::new().child(
                                                    game.dlss
                                                        .as_ref()
                                                        .map(|info| info.overview_label())
                                                        .unwrap_or_else(|| {
                                                            "DLSS not scanned".to_owned()
                                                        }),
                                                ),
                                            ),
                                        )
                                        .when_some(
                                            game.dlss
                                                .as_ref()
                                                .filter(|info| !info.libraries.is_empty()),
                                            |view, info| {
                                                view.child(format!(
                                                    "Saved mode: {}",
                                                    info.mode.label()
                                                ))
                                            },
                                        ),
                                ),
                            ),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap_1p5()
                            .child(
                                Button::new(SharedString::from(format!("launch-{}", game.id)))
                                    .label("LAUNCH")
                                    .icon(Icon::default().path("icons/play.svg"))
                                    .flex_1()
                                    .min_w_0()
                                    .font_family(cx.theme().mono_font_family.clone())
                                    .with_variant(ButtonVariant::Primary)
                                    .text_color(cx.theme().primary_foreground)
                                    .disabled(!can_launch)
                                    .tooltip(launch_tooltip)
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.stop_propagation();
                                        if let Some(app_id) = steam_app_id {
                                            cx.open_url(&format!("steam://rungameid/{app_id}"));
                                        } else if let Some(game_id) = provider_launch_id.clone() {
                                            cx.spawn(async move |_, cx| {
                                                let result = cx
                                                    .background_executor()
                                                    .spawn(async move {
                                                        protonbuddy_lib::providers::spawn(&game_id)
                                                    })
                                                    .await;
                                                if let Err(error) = result {
                                                    tracing::error!(
                                                        %error,
                                                        "Failed to launch provider game"
                                                    );
                                                }
                                            })
                                            .detach();
                                        }
                                    })),
                            )
                            .child(
                                Button::new(SharedString::from(format!("edit-{}", game.id)))
                                    .icon(IconName::Settings2)
                                    .tooltip(format!("Configure {}", game.name))
                                    .disabled(!button_game.is_steam_provider())
                                    .on_click(cx.listener(move |_, _, _, cx| {
                                        cx.stop_propagation();
                                        if !button_game.is_steam_provider() {
                                            return;
                                        }
                                        cx.emit(OpenGameEdit {
                                            game: button_game.clone(),
                                        });
                                    })),
                            ),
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
            .child(div().text_color(muted_foreground).child(text.into()))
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (muted_foreground, danger) = {
            let theme = cx.theme();
            (theme.muted_foreground, theme.danger)
        };

        let (state, scanning, scan_error) = {
            let store = self.games_store.read(cx);
            (
                store.state.clone(),
                store.scanning,
                store.scan_error.clone(),
            )
        };

        let subtitle = match &state {
            LoadState::Loaded(games) => {
                let external = games
                    .iter()
                    .filter(|game| !game.is_steam_provider())
                    .count();
                if external == 0 {
                    format!("Found {} games from Steam libraries.", games.len())
                } else {
                    format!(
                        "Found {} games ({} from non-Steam providers).",
                        games.len(),
                        external
                    )
                }
            }
            _ => "List of games from Steam libraries and other providers.".to_string(),
        };

        let content = match &state {
            LoadState::Idle => self
                .render_message(
                    "Discovering your installed Steam games automatically...",
                    cx,
                )
                .into_any_element(),
            LoadState::Loading => self
                .render_message("Scanning Steam libraries automatically...", cx)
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
                let available = (f32::from(window.viewport_size().width) - 220. - 32.).max(1.);
                let columns = ((available + 16.) / 300.).floor().max(1.);
                let width = ((available - (columns - 1.) * 16.) / columns).max(1.);
                let cards = games
                    .iter()
                    .map(|game| self.render_game_card(game, width, cx).into_any_element())
                    .collect::<Vec<_>>();
                div()
                    .id("games-grid-scroll")
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_wrap()
                    .items_start()
                    .content_start()
                    .gap_4()
                    .overflow_y_scroll()
                    .children(cards)
                    .into_any_element()
            }
        };

        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .h(px(64.))
                    .flex_shrink_0()
                    .px_4()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .child(
                        div().flex().flex_col().gap_1().child(
                            div()
                                .font_family(cx.theme().mono_font_family.clone())
                                .text_lg()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("GAMES LIBRARY"),
                        ),
                    )
                    .when(scanning, |view| {
                        view.child(gpui_component::tag::Tag::new().child("Scanning automatically"))
                    }),
            )
            .child(
                div()
                    .px_4()
                    .py_3()
                    .text_xs()
                    .font_family(cx.theme().mono_font_family.clone())
                    .text_color(muted_foreground)
                    .child(subtitle),
            )
            .when_some(scan_error, |view, error| {
                view.child(
                    div()
                        .text_sm()
                        .text_color(danger)
                        .child(format!("Automatic scan failed: {error}")),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_h_0()
                    .p_4()
                    .pt_0()
                    .child(content),
            )
    }
}
