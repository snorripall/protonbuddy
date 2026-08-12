use crate::ui::game_edit_view::{GameEditView, NavigateBack};
use crate::ui::games_view::{GamesView, OpenGameEdit};
use crate::ui::performance_view::PerformanceView;
use crate::ui::settings::AppSettings;
use crate::ui::state::{GamesStore, SystemInfoStore};
use protonbuddy_lib::models::Game;
use gpui::{App, AssetSource, Context, Entity, Render, SharedString, Subscription, Window, div, prelude::*, px};
use gpui_component::{ActiveTheme, Root, WindowExt, button::{Button, ButtonVariant, ButtonVariants}, dialog::DialogButtonProps, switch::Switch, theme::{Theme, ThemeMode}};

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
    games_view: Entity<GamesView>,
    performance_view: Entity<PerformanceView>,
    game_edit_view: Option<Entity<GameEditView>>,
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
        let games_view = cx.new(|cx| GamesView::new(games_store.clone(), cx));
        let performance_view = cx.new(|cx| PerformanceView::new(games_store.clone(), cx));

        let _subscriptions = vec![cx.subscribe(
            &games_view,
            |this, _, event: &OpenGameEdit, cx| {
                this.open_game_edit(event.game.clone(), cx);
            },
        )];

        // Trigger initial load if scan_on_startup is enabled
        if settings.scan_on_startup {
            games_store.update(cx, |store: &mut GamesStore, cx| {
                store.load(false, cx).detach();
            });
        }

        if settings.should_prompt_consent() {
            let view = cx.weak_entity();
            window.open_dialog(cx, move |dialog, _, _cx| {
                let view_ok = view.clone();
                let view_cancel = view.clone();
                dialog
                    .title("Help improve ProtonBuddy?")
                    .w(px(480.))
                    .child(
                        div().text_sm().child(
                            "Share anonymized, optional telemetry with ProtonBuddy to help recommend the best launch options for your hardware. If enabled, the following data is sent:",
                        ),
                    )
                    .child(
                        div().text_sm().child(
                            "• A salted hardware fingerprint and hardware bucket\n\
                             • App version, game ID, and launch options you use\n\
                             • Hardware: CPU brand, GPU, RAM, distro, kernel, GPU driver\n\
                             • Optional average FPS",
                        ),
                    )
                    .child(
                        div().text_sm().child(
                            "No personal information, file paths, or IP addresses are stored. You can change this anytime in Settings.",
                        ),
                    )
                    .button_props(
                        DialogButtonProps::default()
                            .ok_text("Enable telemetry")
                            .cancel_text("No thanks"),
                    )
                    .confirm()
                    .keyboard(false)
                    .on_ok(move |_, _, cx| {
                        view_ok
                            .update(cx, |this, cx| {
                                this.set_telemetry_consent(true, cx);
                            })
                            .is_ok()
                    })
                    .on_cancel(move |_, _, cx| {
                        view_cancel
                            .update(cx, |this, cx| {
                                this.set_telemetry_consent(false, cx);
                            })
                            .is_ok()
                    })
            });
        }

        Self {
            route: Route::Games,
            games_store,
            games_view,
            performance_view,
            game_edit_view: None,
            system_info: SystemInfoStore::new(),
            settings,
            _subscriptions,
        }
    }

    fn open_game_edit(&mut self, game: Game, cx: &mut Context<Self>) {
        let edit_view = cx.new(|cx| GameEditView::new(game, cx));
        let sub = cx.subscribe(&edit_view, |this, _, _: &NavigateBack, cx| {
            this.game_edit_view = None;
            this.navigate(Route::Games, cx);
        });
        self._subscriptions.push(sub);
        self.game_edit_view = Some(edit_view);
        self.route = Route::GameEdit(String::new());
        cx.notify();
    }

    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        if !matches!(route, Route::GameEdit(_)) {
            self.game_edit_view = None;
        }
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

    fn set_telemetry_consent(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.settings.telemetry_consent = Some(enabled);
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

    fn render_libraries_placeholder(&self) -> impl IntoElement {
        let libraries = [
            ("Main Steam Library", "~/.local/share/Steam/steamapps/common", "STEAM"),
            ("Epic Games Library", "~/Games/Epic", "EPIC"),
            ("GOG Galaxy Library", "~/Games/GOG", "GOG"),
        ];

        div()
            .flex_1()
            .p_4()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(div().text_xl().child("Libraries"))
                    .child("Manage your game libraries.")
                    .children(libraries.map(|(name, path, kind)| {
                        div()
                            .p_4()
                            .border_1()
                            .border_color(gpui::opaque_grey(0.5, 0.3))
                            .rounded_md()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(name))
                            .child(div().text_sm().child(kind))
                            .child(div().text_sm().child(path))
                    })),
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
                    .child(format!("Proton prefix: {}", self.settings.proton_prefix))
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(Switch::new("telemetry-toggle").checked(self.settings.telemetry_enabled()).on_click(
                                cx.listener(|this, value: &bool, _, cx| {
                                    this.set_telemetry_consent(*value, cx);
                                }),
                            ))
                            .child("Share anonymized telemetry"),
                    )
                    .child(format!("Telemetry endpoint: {}", self.settings.telemetry_endpoint)),
            )
    }
}

impl Render for AppView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let active_view = match &self.route {
            Route::Games => self.games_view.clone().into_any_element(),
            Route::GameEdit(_) => match &self.game_edit_view {
                Some(view) => view.clone().into_any_element(),
                None => div().flex_1().p_4().child("No game selected").into_any_element(),
            },
            Route::Libraries => self.render_libraries_placeholder().into_any_element(),
            Route::Performance => self.performance_view.clone().into_any_element(),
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
