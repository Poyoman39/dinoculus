use cpui::Ui;

use crate::review::ReviewView;

pub(super) fn show(view: &mut ReviewView, ui: &mut Ui<'_>) {
    if let Some(message) = view.submit_modal.as_mut() {
        ui.text_input(message)
            .placeholder("Leave a comment (optional)");
    }
}
