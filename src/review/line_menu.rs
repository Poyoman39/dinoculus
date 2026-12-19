use cpui::{IconName, Response, Ui};

use crate::diff::LineRef;
use crate::review::ReviewView;
use crate::settings::get_settings;

const LINE_ACTION_ICONS: [IconName; 3] = [IconName::ExternalLink, IconName::Plus, IconName::Search];

impl ReviewView {
    fn run_line_action(&mut self, action: usize, anchor: LineRef) {
        match action {
            0 => {
                self.cancel_selection();
                self.release_text_selection();
                self.open_in_editor(anchor);
            }
            1 => self.comment_line(anchor),
            _ => self.open_search(self.find_selected_text()),
        }
    }
}

fn get_line_action_labels() -> [String; 3] {
    [
        format!("Open in {}", get_settings().editor),
        "Comment line".to_string(),
        "Find word".to_string(),
    ]
}

pub(super) fn attach_line_menu(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    row: &Response,
    anchor: LineRef,
) {
    if row.secondary_clicked() {
        view.cursor = Some(anchor);
    }
    let chosen = ui.context_menu(row).children(|ui| {
        get_line_action_labels()
            .into_iter()
            .zip(LINE_ACTION_ICONS)
            .enumerate()
            .filter_map(|(action, (label, icon))| {
                ui.menu_item(label).icon(icon).clicked().then_some(action)
            })
            .last()
    });
    if let Some(action) = chosen.flatten() {
        view.run_line_action(action, anchor);
    }
}
