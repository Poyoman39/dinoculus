use std::sync::{Arc, Mutex};
use std::time::Duration;

use cpui::Ui;

use crate::load::LoadStep;
use crate::spinner::{SpinnerSize, show_spinner};
use crate::stolen_line::{StolenLine, show_stolen_line};
use crate::theme;
use crate::window_chrome;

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

pub struct LoadingScreen {
    progress: Arc<LoadProgress>,
    error: Option<String>,
    stolen_line: StolenLine,
}

impl LoadingScreen {
    pub fn new(progress: Arc<LoadProgress>) -> Self {
        Self {
            progress,
            error: None,
            stolen_line: StolenLine::pick(),
        }
    }

    pub fn show_error(&mut self, error: String) {
        self.error = Some(error);
    }

    pub fn ui(&mut self, ui: &mut Ui<'_>) {
        window_chrome::show_title_bar(ui, |ui| {
            if cfg!(target_os = "linux") {
                ui.text("dinoculus");
            }
        });
        ui.column()
            .fill()
            .center()
            .children(|ui| match &self.error {
                None => show_progress(ui, &self.progress, self.stolen_line),
                Some(error) => show_load_error(ui, error),
            });
    }
}

fn show_progress(ui: &mut Ui<'_>, progress: &LoadProgress, stolen_line: StolenLine) {
    ui.request_repaint_after(TICK_INTERVAL);
    ui.column().items_center().gap(4).muted().children(|ui| {
        show_spinner(ui, SpinnerSize::Large);
        ui.text("Loading review…");
        if let Some(step) = progress.describe() {
            ui.text(step).text_sm();
        }
        show_stolen_line(ui, stolen_line);
    });
}

fn show_load_error(ui: &mut Ui<'_>, error: &str) {
    let palette = theme::get_palette(ui);
    ui.column().items_center().gap(8).children(|ui| {
        ui.text("Cannot load the review").font_semibold();
        ui.text(error).text_color(theme::rgb(palette.removed_text));
    });
}
