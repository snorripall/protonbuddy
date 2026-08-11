use crate::ui::state::GamesStore;
use gpui::{Context, Entity, Render, Window, div, prelude::*};

/// Emitted when the user asks to edit a game.
pub struct OpenGameEdit {
    pub game_id: String,
}

pub struct GamesView {
    pub games_store: Entity<GamesStore>,
}

impl GamesView {
    pub fn new(games_store: Entity<GamesStore>, _cx: &mut Context<Self>) -> Self {
        Self { games_store }
    }
}

impl gpui::EventEmitter<OpenGameEdit> for GamesView {}

impl Render for GamesView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child("Games view placeholder")
    }
}
