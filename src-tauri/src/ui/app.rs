use crate::ui::settings::AppSettings;
use crate::ui::state::{GamesStore, LoadState, SystemInfoStore};
use gpui::{App, AssetSource, Context, Entity, Render, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_component::{ActiveTheme, Root, button::{Button, ButtonVariant, ButtonVariants}, theme::{Theme, ThemeMode}};

/// Filesystem-backed asset source so `img()` can load locally cached cover art.
struct FsAssets;

impl AssetSource for FsAssets {
    fn load(&self, path: &str) -> anyhow::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        std::fs::read(path)
            .map(Into::into)
            .map_err(Into::into)
            .map(Some)
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        Ok(std::fs::read_dir(path)?
            .filter_map(|entry| {
                Some(SharedString::from(
                    entry.ok()?.path().to_string_lossy().into_owned(),
                ))
            })
            .collect::<Vec<_>>())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Route {
    Games,
    GameEdit(String),
    Libraries,
    Performance,
    Settings,
}

pub struct AppView {
    route: Route,
    games_store: Entity<GamesStore>,
    system_info: SystemInfoStore,
    settings: AppSettings,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = crate::ui::settings::load();

        // Apply theme based on settings
        let mode = if settings.dark_mode {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        Theme::change(mode, Some(window), cx);

        let games_store = cx.new(|cx| GamesStore::new(cx));

        // Trigger initial load if scan_on_startup is enabled
        if settings.scan_on_startup {
            games_store.update(cx, |store: &mut GamesStore, cx| {
                store.load(false, cx).detach();
            });
        }

        Self {
            route: Route::Games,
            games_store,
            system_info: SystemInfoStore::new(),
            settings,
            _subscriptions: vec![],
        }
    }

    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        self.route = route;
        cx.notify();
    }

    fn toggle_dark_mode(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settings.dark_mode = !self.settings.dark_mode;
        let mode = if self.settings.dark_mode {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        Theme::change(mode, Some(window), cx);
        crate::ui::settings::save(&self.settings).ok();
        cx.notify();
    }

    fn render_nav(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_route = self.route.clone();

        div()
            .w(px(200.0))
            .h_full()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .flex()
            .flex_col()
            .p_4()
            .gap_2()
            .child(
                div()
                    .text_lg()
                    .font_weight(gpui::FontWeight::BOLD)
                    .child("ProtonBuddy"),
            )
            .child(
                Button::new("nav-games")
                    .label("Games")
                    .with_variant(if matches!(active_route, Route::Games | Route::GameEdit(_)) {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.navigate(Route::Games, cx);
                    })),
            )
            .child(
                Button::new("nav-libraries")
                    .label("Libraries")
                    .with_variant(if matches!(active_route, Route::Libraries) {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.navigate(Route::Libraries, cx);
                    })),
            )
            .child(
                Button::new("nav-performance")
                    .label("Performance")
                    .with_variant(if matches!(active_route, Route::Performance) {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.navigate(Route::Performance, cx);
                    })),
            )
            .child(
                Button::new("nav-settings")
                    .label("Settings")
                    .with_variant(if matches!(active_route, Route::Settings) {
                        ButtonVariant::Primary
                    } else {
                        ButtonVariant::Secondary
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.navigate(Route::Settings, cx);
                    })),
            )
    }

    fn render_games_placeholder(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.games_store.read(cx);

        div()
            .flex_1()
            .p_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_xl().child("Games"))
                    .child(match &store.state {
                        LoadState::Idle => div().child("Ready to scan"),
                        LoadState::Loading => div().child("Loading games..."),
                        LoadState::Loaded(games) => div().child(format!("Found {} games", games.len())),
                        LoadState::Error(e) => div().child(format!("Error: {}", e)),
                    }),
            )
    }

    fn render_libraries_placeholder(&self) -> impl IntoElement {
        div()
            .flex_1()
            .p_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_xl().child("Libraries"))
                    .child("Steam library management (placeholder)"),
            )
    }

    fn render_performance_placeholder(&self) -> impl IntoElement {
        div()
            .flex_1()
            .p_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_xl().child("Performance"))
                    .child("Performance monitoring (placeholder)"),
            )
    }

    fn render_settings_placeholder(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex_1()
            .p_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_xl().child("Settings"))
                    .child(
                        Button::new("toggle-dark-mode")
                            .label(if self.settings.dark_mode {
                                "Switch to Light Mode"
                            } else {
                                "Switch to Dark Mode"
                            })
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.toggle_dark_mode(window, cx);
                            })),
                    )
                    .child(format!("Proton prefix: {}", self.settings.proton_prefix)),
            )
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_view = match &self.route {
            Route::Games => self.render_games_placeholder(cx).into_any_element(),
            Route::GameEdit(game_id) => div()
                .flex_1()
                .p_4()
                .child(format!("Edit game: {}", game_id))
                .into_any_element(),
            Route::Libraries => self.render_libraries_placeholder().into_any_element(),
            Route::Performance => self.render_performance_placeholder().into_any_element(),
            Route::Settings => self.render_settings_placeholder(cx).into_any_element(),
        };

        div()
            .size_full()
            .flex()
            .flex_row()
            .child(self.render_nav(cx))
            .child(active_view)
            .children(Root::render_dialog_layer(_window, cx))
    }
}

pub fn run() {
    tracing_subscriber::fmt().init();

    gpui::Application::new().with_assets(FsAssets).run(|cx: &mut App| {
        gpui_component::init(cx);

        let bounds = gpui::Bounds::centered(None, gpui::size(px(1000.0), px(700.0)), cx);
        cx.open_window(
            gpui::WindowOptions {
                window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                window.set_window_title("Proton Buddy");
                let view = cx.new(|cx| AppView::new(window, cx));
                cx.new(|cx| Root::new(view, window, cx))
            },
        )
        .unwrap();

        cx.activate(true);
    });
}
