// SPIKE — removed in Task 11 cleanup.

use gpui::{
    div, px, size, uniform_list, App, Application, Bounds, Context, IntoElement, Render, Subscription,
    Window, WindowBounds, WindowOptions,
};
use gpui::prelude::*;
use gpui_component::{
    ActiveTheme, WindowExt,
    button::Button,
    input::{Input, InputEvent, InputState},
    Root,
};

pub struct SpikeView {
    input_state: gpui::Entity<InputState>,
    _subscriptions: Vec<Subscription>,
}

impl SpikeView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input_state = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Type launch options here…")
                .default_value("")
        });

        let _subscriptions = vec![cx.subscribe_in(
            &input_state,
            window,
            {
                let input_state = input_state.clone();
                move |_this, _, event: &InputEvent, _window, cx| {
                    if matches!(event, InputEvent::Change) {
                        let value = input_state.read(cx).value();
                        println!("input changed: {value}");
                        cx.notify();
                    }
                }
            },
        )];

        Self {
            input_state,
            _subscriptions,
        }
    }

    fn print_value(&mut self, _: &gpui::ClickEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let value = self.input_state.read(cx).value();
        println!("input value is: {value}");
    }

    fn show_dialog(&mut self, _: &gpui::ClickEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.open_dialog(cx, |dialog, _, _| {
            dialog
                .title("Spike dialog")
                .child("gpui-component modal overlay is working on Linux.")
                .alert()
                .on_ok(|_, _, _| true)
        });
    }
}

impl Render for SpikeView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .p_4()
            .gap_4()
            .flex()
            .flex_row()
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .border_1()
                    .border_color(cx.theme().border)
                    .child(
                        uniform_list(
                            "spike-rows",
                            500,
                            |range: std::ops::Range<usize>, _window, _cx| {
                                range
                                    .map(|ix| {
                                        let row = ix + 1;
                                        div()
                                            .id(ix)
                                            .px_2()
                                            .py_1()
                                            .child(format!("Row {row}"))
                                    })
                                    .collect::<Vec<_>>()
                            },
                        )
                        .h_full(),
                    ),
            )
            .child(
                div()
                    .w(px(360.0))
                    .h_full()
                    .p_4()
                    .gap_4()
                    .flex()
                    .flex_col()
                    .child(Input::new(&self.input_state))
                    .child(
                        Button::new("print")
                            .label("Print input value")
                            .on_click(cx.listener(Self::print_value)),
                    )
                    .child(
                        Button::new("open-dialog")
                            .label("Open dialog")
                            .on_click(cx.listener(Self::show_dialog)),
                    ),
            )
            .children(Root::render_dialog_layer(window, cx))
    }
}

pub fn run() {
    Application::new().run(|cx: &mut App| {
        gpui_component::init(cx);

        let bounds = Bounds::centered(None, size(px(1000.0), px(700.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            |window, cx| {
                window.set_window_title("Proton Buddy");
                let view = cx.new(|cx| SpikeView::new(window, cx));
                cx.new(|cx| Root::new(view, window, cx))
            },
        )
        .unwrap();

        cx.activate(true);
    });
}
