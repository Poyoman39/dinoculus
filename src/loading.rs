use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    Context, FontWeight, IntoElement, ParentElement, Render, SharedString, Styled, Subscription,
    Task, Window, div, rgb,
};

use crate::load::LoadStep;
use crate::spinner::{SpinnerSize, render_spinner};
use crate::stolen_line::{StolenLine, render_stolen_line};
use crate::theme;
use crate::window_chrome;
use gpui_component::{TitleBar, window_border};

const TICK_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Default)]
pub struct LoadProgress(Mutex<Option<LoadStep>>);

impl LoadProgress {
    pub fn report(&self, step: LoadStep) {
        if let Ok(mut current) = self.0.lock() {
            *current = Some(step);
        }
    }

    fn describe(&self) -> Option<String> {
        self.0.lock().ok()?.as_ref().map(describe_step)
    }
}

fn describe_step(step: &LoadStep) -> String {
    match step {
        LoadStep::Running {
            started,
            step: Some(text),
        } => format!("{text}… {}s", started.elapsed().as_secs()),
        LoadStep::Running {
            started,
            step: None,
        } => {
            format!("Running load command… {}s", started.elapsed().as_secs())
        }
        LoadStep::Reading => "Reading file…".to_string(),
        LoadStep::ParsingOutput => "Parsing load output…".to_string(),
        LoadStep::ParsingFiles { parsed, total } => {
            format!("Parsing files… {}%", parsed * 100 / total)
        }
    }
}

pub struct LoadingView {
    progress: Arc<LoadProgress>,
    error: Option<SharedString>,
    ticker: Option<Task<()>>,
    stolen_line: StolenLine,
    _appearance: Subscription,
}

impl LoadingView {
    pub fn new(progress: Arc<LoadProgress>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let appearance = cx.observe_window_appearance(window, |_, window, cx| {
            theme::apply_appearance(window.appearance(), cx);
            cx.notify();
        });
        let ticker = cx.spawn(async move |view, cx| {
            while view.update(cx, |_, cx| cx.notify()).is_ok() {
                cx.background_executor().timer(TICK_INTERVAL).await;
            }
        });
        Self {
            progress,
            error: None,
            ticker: Some(ticker),
            stolen_line: StolenLine::pick(),
            _appearance: appearance,
        }
    }

    pub fn show_error(&mut self, error: SharedString, cx: &mut Context<Self>) {
        self.error = Some(error);
        self.ticker = None;
        cx.notify();
    }
}

impl Render for LoadingView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let palette = theme::get_palette(cx);
        let radii = window_chrome::update_window(window, cx);
        let client_decorated = window_chrome::is_client_decorated(window);
        let content = match &self.error {
            None => div()
                .flex()
                .flex_col()
                .items_center()
                .gap_1()
                .text_color(rgb(palette.text_muted))
                .child(render_spinner("loading-spinner", SpinnerSize::Large))
                .child("Loading review…")
                .children(
                    self.progress
                        .describe()
                        .map(|step| div().text_sm().child(step)),
                )
                .child(render_stolen_line(self.stolen_line, cx)),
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
        let titlebar = client_decorated.then(|| {
            let left = window_chrome::render_window_controls(
                window,
                cx,
                palette,
                window_chrome::WindowControlSide::Left,
            );
            let right = window_chrome::render_window_controls(
                window,
                cx,
                palette,
                window_chrome::WindowControlSide::Right,
            );
            TitleBar::new()
                .window_controls(false)
                .h(window_chrome::CUSTOM_TITLE_BAR_HEIGHT)
                .children(left)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .flex()
                        .items_center()
                        .child("dinoculus"),
                )
                .children(right)
        });
        let body = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(palette.window))
            .children(titlebar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(content),
            );
        window_border().child(window_chrome::apply_radii(body, radii))
    }
}
