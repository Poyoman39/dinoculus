use cpui::{CursorIcon, Response, Ui};

use crate::theme;

#[derive(Clone, Copy)]
pub enum ButtonSize {
    Regular,
    Small,
    Compact,
}

pub fn show_button(
    ui: &mut Ui<'_>,
    size: ButtonSize,
    enabled: bool,
    content: impl FnOnce(&mut Ui<'_>),
) -> Response {
    let palette = theme::get_palette(ui);
    let (height, padding, text_size) = match size {
        ButtonSize::Regular => (28., 14., 12.5),
        ButtonSize::Small => (24., 10., 11.),
        ButtonSize::Compact => (18., 7., 11.),
    };
    let gap = if matches!(size, ButtonSize::Compact) {
        4
    } else {
        6
    };
    let text_color = if enabled {
        palette.button_text
    } else {
        palette.text_faint
    };
    let (_, response) = ui
        .row()
        .h(height)
        .px(padding)
        .gap(gap)
        .rounded_full()
        .bg(theme::rgb(palette.button))
        .font_medium()
        .text_size(text_size)
        .text_color(theme::rgb(text_color))
        .disabled(!enabled)
        .when(enabled, |button| {
            button.hover(|style| style.bg(theme::rgb(palette.button_hover)))
        })
        .children_with_response(content);
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    response
}

pub fn show_small_button(ui: &mut Ui<'_>, label: &str) -> Response {
    show_button(ui, ButtonSize::Small, true, |ui| {
        ui.text(label);
    })
}

pub fn show_segmented(ui: &mut Ui<'_>, labels: &[&str], selected: usize) -> Option<usize> {
    let mut choice = selected;
    let changed = ui.segmented(&mut choice).small().children(|group| {
        for (index, label) in labels.iter().enumerate() {
            group.item(index, *label);
        }
    });
    changed.then_some(choice)
}

pub fn show_divider(ui: &mut Ui<'_>) {
    let palette = theme::get_palette(ui);
    ui.row()
        .w(1)
        .h(14)
        .bg(theme::rgb(palette.button_divider))
        .children(|_| {});
}
