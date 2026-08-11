use crate::ui::state::GamesStore;
use gpui::{Context, Entity, Render, Window, div, prelude::*};

pub struct PerformanceView {
    pub games_store: Entity<GamesStore>,
}

impl PerformanceView {
    pub fn new(games_store: Entity<GamesStore>, _cx: &mut Context<Self>) -> Self {
        Self { games_store }
    }
}

impl Render for PerformanceView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child("Performance view placeholder")
    }
}
