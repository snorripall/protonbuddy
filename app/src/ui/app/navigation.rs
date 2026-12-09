use super::{AppView, Route};
use crate::ui::state::LibraryLoadState;
use gpui::{Context, div, prelude::*, px, svg};
use gpui_component::{
    ActiveTheme,
    button::{Button, ButtonVariants},
};
use protonbuddy_lib::steam::context::Availability;

impl AppView {
    pub(super) fn render_nav(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let active_route = self.route.clone();

        div()
            .w(px(220.0))
            .flex_shrink_0()
            .h_full()
            .bg(cx.theme().sidebar)
            .border_r_1()
            .border_color(cx.theme().border)
            .flex()
            .flex_col()
            .font_family(cx.theme().mono_font_family.clone())
            .text_sm()
            .child(
                // Match content chrome headers (GAMES LIBRARY / RELEASE NOTES): 64px row,
                // text_lg + semibold. GPUI paints SVGs with text_color (asset fills ignored).
                div()
                    .h(px(64.))
                    .flex()
                    .items_center()
                    .gap_2()
                    .px_4()
                    .border_b_1()
                    .border_color(cx.theme().border)
                    .text_lg()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(
                        svg()
                            .path("icons/logo-heart.svg")
                            .w(px(26.))
                            .h(px(22.))
                            .flex_shrink_0()
                            .text_color(cx.theme().primary),
                    )
                    .child("PROTON BUDDY"),
            )
            .child(div().h_2())
            .children(
                [
                    ("nav-games", "Games", Route::Games),
                    ("nav-libraries", "Libraries", Route::Libraries),
                    ("nav-performance", "Performance", Route::Performance),
                    ("nav-settings", "Settings", Route::Settings),
                ]
                .into_iter()
                .map(|(id, label, route)| {
                    let selected = route == active_route
                        || matches!((&route, &active_route), (Route::Games, Route::GameEdit(_)))
                        || matches!(
                            (&route, &active_route),
                            (Route::Settings, Route::ReleaseNotes)
                        );
                    let count = if matches!(route, Route::Games) {
                        self.games_store
                            .read(cx)
                            .games()
                            .map(|games| games.len().to_string())
                    } else {
                        None
                    };
                    Button::new(id)
                        .ghost()
                        .w_full()
                        .h(px(44.))
                        .px_5()
                        .justify_start()
                        .text_color(cx.theme().muted_foreground)
                        .when(selected, |item| {
                            item.bg(cx.theme().sidebar_accent)
                                .text_color(cx.theme().primary)
                        })
                        .label(match count {
                            Some(count) => format!("{label}  {count}"),
                            None => label.to_owned(),
                        })
                        .on_click(
                            cx.listener(move |this, _, _, cx| this.navigate(route.clone(), cx)),
                        )
                }),
            )
    }

    pub(super) fn render_libraries(&self, cx: &gpui::App) -> impl IntoElement {
        let state = self.games_store.read(cx).libraries.clone();
        let description = match &state {
            LibraryLoadState::Loading => "Discovering Steam libraries...".to_owned(),
            LibraryLoadState::Missing => "No Steam installation found.".to_owned(),
            LibraryLoadState::Error => {
                "Unable to read Steam libraries. Check the installation and permissions.".to_owned()
            }
            LibraryLoadState::Loaded { root, .. } => {
                format!("Steam installation: {}", root.display())
            }
        };

        div().flex_1().min_w_0().p_4().child(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .child(
                    div()
                        .h(px(48.))
                        .font_family(cx.theme().mono_font_family.clone())
                        .text_lg()
                        .child("LIBRARIES"),
                )
                .child(description)
                .children(match state {
                    LibraryLoadState::Loaded { root, libraries } => libraries
                        .into_iter()
                        .map(|library| {
                            let name = if library.id.root == root {
                                "Main Steam Library"
                            } else {
                                "Steam Library"
                            };
                            let availability = match library.availability {
                                Availability::Available => "Available",
                                Availability::Missing => "Missing",
                                Availability::Denied => "Permission denied",
                                Availability::Unavailable => "Unavailable",
                            };
                            div()
                                .p_4()
                                .border_1()
                                .border_color(cx.theme().border)
                                .bg(cx.theme().group_box)
                                .flex()
                                .flex_col()
                                .gap_1()
                                .child(div().font_weight(gpui::FontWeight::SEMIBOLD).child(name))
                                .child(div().text_sm().child(availability))
                                .child(
                                    div()
                                        .text_sm()
                                        .child(library.registered_path.display().to_string()),
                                )
                        })
                        .collect::<Vec<_>>(),
                    _ => Vec::new(),
                }),
        )
    }
}
