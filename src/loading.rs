use gpui::{
    Context, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled, Subscription,
    Window, div, rgb,
};

use crate::theme;

pub struct LoadingView {
    error: Option<SharedString>,
    _appearance: Subscription,
}

impl LoadingView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            theme::apply_appearance(window.appearance(), cx);
            cx.notify();
        });
        Self {
            error: None,
            _appearance: appearance,
        }
    }

    pub fn show_error(&mut self, error: SharedString, cx: &mut Context<Self>) {
        self.error = Some(error);
        cx.notify();
    }
}

impl Render for LoadingView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::get_palette(cx);
        let content = match &self.error {
            None => div()
                .text_color(rgb(palette.text_muted))
                .child("Loading review…"),
            Some(error) => div()
                .flex()
                .flex_col()
                .items_center()
                .gap_2()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(palette.text))
                        .child("Cannot load the review"),
                )
                .child(
                    div()
                        .text_color(rgb(palette.removed_text))
                        .child(error.clone()),
                ),
        };
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(palette.window))
            .child(content)
    }
}
