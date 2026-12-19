use cpui::{Color, Ui};

const ELLIPSIS: &str = "…";

#[derive(Clone, Copy)]
pub enum Ellipsis {
    Start,
    Middle,
    End,
}

pub(super) fn show_path_label(
    ui: &mut Ui<'_>,
    path: &str,
    ellipsis: Ellipsis,
    dir_color: Option<Color>,
) {
    let dir_color = dir_color.filter(|_| matches!(ellipsis, Ellipsis::Start));
    ui.text(path)
        .truncate()
        .when_some(dir_color, |text, color| text.text_color(color));
}

fn find_suffix_start(
    width: f32,
    x_for_index: &impl Fn(usize) -> f32,
    available: f32,
    starts: impl IntoIterator<Item = usize>,
) -> Option<usize> {
    starts
        .into_iter()
        .find(|&index| width - x_for_index(index) <= available)
}

fn format_start(
    path: &str,
    width: f32,
    x_for_index: &impl Fn(usize) -> f32,
    available: f32,
) -> String {
    let start = find_suffix_start(
        width,
        x_for_index,
        available,
        path.char_indices().map(|(index, _)| index),
    )
    .unwrap_or(path.len());
    format!("{ELLIPSIS}{}", &path[start..])
}

fn format_end(path: &str, x_for_index: &impl Fn(usize) -> f32, available: f32) -> String {
    let end = path
        .char_indices()
        .map(|(index, _)| index)
        .rev()
        .find(|&index| x_for_index(index) <= available)
        .unwrap_or(0);
    format!("{}{ELLIPSIS}", &path[..end])
}

fn format_middle(
    path: &str,
    width: f32,
    x_for_index: &impl Fn(usize) -> f32,
    available: f32,
) -> String {
    path.find('/')
        .map(|slash| slash + 1)
        .filter(|&head_end| x_for_index(head_end) <= available)
        .map(|head_end| {
            let rest = &path[head_end..];
            let segment_starts = rest.match_indices('/').map(|(index, _)| head_end + index);
            let char_starts = rest.char_indices().map(|(index, _)| head_end + index);
            let tail_width = available - x_for_index(head_end);
            let start = find_suffix_start(
                width,
                x_for_index,
                tail_width,
                segment_starts.chain(char_starts),
            )
            .unwrap_or(path.len());
            format!("{}{ELLIPSIS}{}", &path[..head_end], &path[start..])
        })
        .unwrap_or_else(|| format_end(path, x_for_index, available))
}
