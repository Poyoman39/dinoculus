use cpui::Ui;

use crate::theme;

pub fn show_title_bar(ui: &mut Ui<'_>, content: impl FnOnce(&mut Ui<'_>)) {
    let insets = ui.title_bar_insets();
    ui.row()
        .w_fill()
        .h(theme::TITLEBAR_HEIGHT)
        .gap(theme::GAP)
        .pl(insets.left.max(theme::GAP))
        .pr(insets.right.max(theme::GAP))
        .drag_window()
        .children(content);
}
