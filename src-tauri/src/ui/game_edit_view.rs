use gpui::{Context, Render, Window, div, prelude::*};

pub struct GameEditView {
    pub game_id: String,
}

impl GameEditView {
    pub fn new(game_id: String, _cx: &mut Context<Self>) -> Self {
        Self { game_id }
    }
}

impl Render for GameEditView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(format!("Edit game: {}", self.game_id))
    }
}
