use crate::ui::game_edit_view::{GameEditView, NavigateBack};
use crate::ui::games_view::{GamesView, OpenGameEdit};
use crate::ui::performance_view::PerformanceView;
use crate::ui::release_notes::ReleaseNotesView;
use crate::ui::settings::AppSettings;
use crate::ui::state::{GamesStore, SystemInfoStore};
use gpui::{Context, Entity, MouseButton, Render, Subscription, Window, div, hsla, prelude::*};
use gpui_component::{ActiveTheme, Root, theme::ThemeMode};
use protonbuddy_lib::models::Game;
use protonbuddy_lib::update::UpdateOffer;

mod consent;
mod navigation;
mod persistence;
mod release_notes;
mod settings_view;
mod startup;
mod update_prompt;
pub use startup::run;

#[derive(Debug, Clone, PartialEq)]
pub enum Route {
    Games,
    GameEdit(String),
    Libraries,
    Performance,
    Settings,
    ReleaseNotes,
}

pub struct AppView {
    route: Route,
    games_store: Entity<GamesStore>,
    games_view: Entity<GamesView>,
    performance_view: Entity<PerformanceView>,
    release_notes_view: Entity<ReleaseNotesView>,
    game_edit_view: Option<Entity<GameEditView>>,
    system_info: SystemInfoStore,
    settings: AppSettings,
    settings_loaded: bool,
    persistence: crate::ui::settings::SettingsPersistence,
    report_status: Option<String>,
    /// Status line for automatic / manual update checks (Settings + dialogs).
    update_status: Option<String>,
    /// Ensures the post-consent startup check runs at most once per session.
    update_check_started: bool,
    /// Kept while the update prompt is active (including while reading notes).
    pending_update_offer: Option<UpdateOffer>,
    /// Re-open the update dialog on the next render after leaving release notes.
    reopen_update_dialog: bool,
    _subscriptions: Vec<Subscription>,
}

impl AppView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::default();

        // Apply theme based on settings
        let mode = if settings.dark_mode {
            ThemeMode::Dark
        } else {
            ThemeMode::Light
        };
        crate::ui::theme::apply(mode, window, cx);

        let games_store = cx.new(|cx| GamesStore::new(cx));
        let games_view = cx.new(|cx| GamesView::new(games_store.clone(), cx));
        let performance_view = cx.new(|cx| PerformanceView::new(games_store.clone(), cx));
        let release_notes_view = cx.new(|cx| {
            let view = ReleaseNotesView::new(cx);
            ReleaseNotesView::load_async(cx);
            view
        });

        let _subscriptions =
            vec![
                cx.subscribe(&games_view, |this, _, event: &OpenGameEdit, cx| {
                    this.open_game_edit(event.game.clone(), cx);
                }),
            ];

        games_store.update(cx, |store: &mut GamesStore, cx| {
            store.load(cx).detach();
        });

        let mut view = Self {
            route: Route::Games,
            games_store,
            games_view,
            performance_view,
            release_notes_view,
            game_edit_view: None,
            system_info: SystemInfoStore::new(),
            settings,
            settings_loaded: false,
            persistence: crate::ui::settings::SettingsPersistence::default(),
            report_status: None,
            update_status: None,
            update_check_started: false,
            pending_update_offer: None,
            reopen_update_dialog: false,
            _subscriptions,
        };
        view.load_settings(window, cx);
        view
    }

    fn open_game_edit(&mut self, game: Game, cx: &mut Context<Self>) {
        self.games_store
            .update(cx, |store, cx| store.load(cx).detach());
        let store = self.games_store.clone();
        let edit_view = cx.new(|cx| GameEditView::new(game, store, cx));
        let sub = cx.subscribe(&edit_view, |this, _, _: &NavigateBack, cx| {
            this.game_edit_view = None;
            this.navigate(Route::Games, cx);
        });
        self._subscriptions.push(sub);
        let dlss_sub = cx.subscribe(
            &edit_view,
            |this, _, event: &crate::ui::dlss_panel::DlssUpdated, cx| {
                this.games_store.update(cx, |store, cx| {
                    if let crate::ui::state::LoadState::Loaded(games) = &mut store.state {
                        if let Some(game) = games.iter_mut().find(|game| game.id == event.game_id) {
                            game.dlss = Some(event.info.clone());
                        }
                    }
                    cx.notify();
                });
            },
        );
        self._subscriptions.push(dlss_sub);
        self.game_edit_view = Some(edit_view);
        self.route = Route::GameEdit(String::new());
        cx.notify();
    }

    fn navigate(&mut self, route: Route, cx: &mut Context<Self>) {
        let leaving_release_notes = matches!(self.route, Route::ReleaseNotes)
            && !matches!(route, Route::ReleaseNotes);
        if !matches!(route, Route::GameEdit(_)) {
            self.game_edit_view = None;
        }
        self.route = route;
        if leaving_release_notes && self.pending_update_offer.is_some() {
            // Notes closed the update dialog; restore Update / Not now / Skip.
            self.reopen_update_dialog = true;
        }
        if matches!(self.route, Route::Games | Route::Performance) {
            self.games_store.update(cx, |store, cx| {
                store.load(cx).detach();
            });
        }
        cx.notify();
    }
}

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.reopen_update_dialog {
            self.reopen_update_dialog = false;
            if let Some(offer) = self.pending_update_offer.clone() {
                self.open_update_available_dialog(offer, window, cx);
            }
        }

        let active_view = match &self.route {
            Route::Games => self.games_view.clone().into_any_element(),
            Route::GameEdit(_) => match &self.game_edit_view {
                Some(view) => view.clone().into_any_element(),
                None => div()
                    .flex_1()
                    .p_4()
                    .child("No game selected")
                    .into_any_element(),
            },
            Route::Libraries => self.render_libraries(cx).into_any_element(),
            Route::Performance => self.performance_view.clone().into_any_element(),
            Route::Settings => self.render_settings_placeholder(cx).into_any_element(),
            Route::ReleaseNotes => self.release_notes_view.clone().into_any_element(),
        };

        // Host dialogs in an absolute full-window layer so GPUI hit-testing and
        // gpui-component's anchored confirm (crash/telemetry) share a real
        // containing block. A zero-size block sibling after `size_full` content
        // still painted the modal via `anchored().snap_to_window()`, but clicks
        // passed through to Launch/cards underneath.
        div()
            .size_full()
            .relative()
            .bg(cx.theme().background)
            .text_color(cx.theme().foreground)
            .font_family(cx.theme().font_family.clone())
            .text_sm()
            .child(
                div()
                    .size_full()
                    .flex()
                    .flex_row()
                    .child(self.render_nav(cx))
                    .child(active_view),
            )
            .children(Root::render_dialog_layer(window, cx).map(|layer| {
                // Absolute full-window host paints the 85% black scrim and
                // occludes hit-testing so Launch/cards under a confirm cannot
                // receive clicks. gpui-component's theme.overlay is near-clear
                // by default and does not reliably fill this host, so the
                // backdrop lives here.
                div()
                    .id("dialog-layer")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .bg(hsla(0., 0., 0., 0.85))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                        cx.stop_propagation();
                    })
                    .child(layer)
            }))
    }
}
