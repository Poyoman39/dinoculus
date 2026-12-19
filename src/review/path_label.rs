use cpui::{Color, Font, FontSystem, Response, TextDirection, Ui};

const ELLIPSIS: &str = "…";
const TOOLTIP_TEXT_SIZE: f32 = 12.;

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
    font: Font,
    dir_color: Option<Color>,
) {
    let measured = scale_font(font, ui.theme().text_size(font.size));
    ui.row()
        .w_fill()
        .overflow_hidden()
        .font(font.kind)
        .font_weight(font.weight)
        .text_size(font.size)
        .when(font.italic, |label| label.italic())
        .children(|ui| {
            let available = ui.available_width();
            let shown = fit_path(ui.font_system(), measured, path, ellipsis, available);
            let dir_end =
                dir_color.and_then(|color| shown.rfind('/').map(|slash| (slash + 1, color)));
            ui.rich_text::<()>(|text| match dir_end {
                Some((end, color)) => {
                    text.text(&shown[..end]).text_color(color);
                    text.text(&shown[end..]);
                }
                None => {
                    text.text(&shown);
                }
            })
            .truncate();
        });
}

pub(super) fn show_path_tooltip(ui: &mut Ui<'_>, target: &Response, path: &str) {
    ui.tooltip_with(target, path).children(|ui| {
        let dir_color = ui.theme().muted_foreground;
        show_path_label(
            ui,
            path,
            Ellipsis::Start,
            Font::ui(TOOLTIP_TEXT_SIZE),
            Some(dir_color),
        );
    });
}

fn scale_font(font: Font, size: f32) -> Font {
    let sized = Font::new(font.kind, size).weight(font.weight);
    if font.italic { sized.italic() } else { sized }
}

fn fit_path(
    fonts: &FontSystem,
    font: Font,
    path: &str,
    ellipsis: Ellipsis,
    available: f32,
) -> String {
    let width = fonts.measure(font, path);
    if width <= available {
        return path.to_string();
    }
    let mut edges = Vec::new();
    fonts.clusters(font, path, TextDirection::Ltr, |cluster| {
        edges.push((cluster.range.start, cluster.x))
    });
    let x_for_index = |index: usize| {
        edges
            .get(edges.partition_point(|(start, _)| *start < index))
            .map_or(width, |(_, x)| *x)
    };
    let room = available - fonts.measure(font, ELLIPSIS);
    match ellipsis {
        Ellipsis::Start => format_start(path, width, &x_for_index, room),
        Ellipsis::Middle => format_middle(path, width, &x_for_index, room),
        Ellipsis::End => format_end(path, &x_for_index, room),
    }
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
