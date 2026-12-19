use cpui::{Response, Ui};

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
    let (_, response) = ui
        .row()
        .when(matches!(size, ButtonSize::Compact), |button| button.gap(4))
        .disabled(!enabled)
        .children_with_response(content);
    response
}

pub fn show_small_button(ui: &mut Ui<'_>, label: &str) -> Response {
    ui.button(label).small().response()
}

pub fn show_segmented(ui: &mut Ui<'_>, labels: &[&str], selected: usize) -> Option<usize> {
    labels
        .iter()
        .enumerate()
        .map(|(index, label)| {
            (
                index,
                ui.button(*label)
                    .small()
                    .when(index != selected, |button| button.ghost())
                    .clicked(),
            )
        })
        .filter(|(_, clicked)| *clicked)
        .map(|(index, _)| index)
        .last()
}

pub fn show_divider(ui: &mut Ui<'_>) {
    ui.vertical_separator();
}
