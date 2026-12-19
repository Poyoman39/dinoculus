use gpui::{
    AnyView, App, Bounds, Element, ElementId, GlobalElementId, Hsla, InspectorElementId, LayoutId,
    Pixels, ShapedLine, SharedString, Styled, TextAlign, TextRun, Window, size,
};
use gpui_component::tooltip::Tooltip;

const ELLIPSIS: &str = "…";

#[derive(Clone, Copy)]
pub enum Ellipsis {
    Start,
    Middle,
    End,
}

pub struct PathLabel {
    path: SharedString,
    ellipsis: Ellipsis,
    dir_color: Option<Hsla>,
}

pub struct PathLabelLayout {
    full_line: ShapedLine,
    run: TextRun,
    font_size: Pixels,
    line_height: Pixels,
}

pub fn render_path_label(path: SharedString, ellipsis: Ellipsis) -> PathLabel {
    PathLabel {
        path,
        ellipsis,
        dir_color: None,
    }
}

impl PathLabel {
    pub fn dir_color(mut self, color: impl Into<Hsla>) -> Self {
        self.dir_color = Some(color.into());
        self
    }
}

pub fn build_path_tooltip(
    path: SharedString,
    dir_color: Hsla,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |window, cx| {
        let path = path.clone();
        Tooltip::element(move |_, _| {
            render_path_label(path.clone(), Ellipsis::Start).dir_color(dir_color)
        })
        .text_size(crate::text_zoom::scaled_px(14.))
        .line_height(crate::text_zoom::scaled_px(20.))
        .build(window, cx)
    }
}

fn build_runs(text: &str, run: &TextRun, dir_color: Option<Hsla>) -> Vec<TextRun> {
    let split = dir_color.and_then(|color| text.rfind('/').map(|index| (index + 1, color)));
    split.map_or_else(
        || {
            vec![TextRun {
                len: text.len(),
                ..run.clone()
            }]
        },
        |(dir_len, color)| {
            [
                TextRun {
                    len: dir_len,
                    color,
                    ..run.clone()
                },
                TextRun {
                    len: text.len() - dir_len,
                    ..run.clone()
                },
            ]
            .into_iter()
            .filter(|run| run.len > 0)
            .collect()
        },
    )
}

fn find_suffix_start(
    line: &ShapedLine,
    available: Pixels,
    starts: impl IntoIterator<Item = usize>,
) -> Option<usize> {
    starts
        .into_iter()
        .find(|&index| line.width - line.x_for_index(index) <= available)
}

fn format_start(path: &str, line: &ShapedLine, available: Pixels) -> String {
    let start = find_suffix_start(line, available, path.char_indices().map(|(index, _)| index))
        .unwrap_or(path.len());
    format!("{ELLIPSIS}{}", &path[start..])
}

fn format_end(path: &str, line: &ShapedLine, available: Pixels) -> String {
    let end = path
        .char_indices()
        .map(|(index, _)| index)
        .rev()
        .find(|&index| line.x_for_index(index) <= available)
        .unwrap_or(0);
    format!("{}{ELLIPSIS}", &path[..end])
}

fn format_middle(path: &str, line: &ShapedLine, available: Pixels) -> String {
    path.find('/')
        .map(|slash| slash + 1)
        .filter(|&head_end| line.x_for_index(head_end) <= available)
        .map(|head_end| {
            let rest = &path[head_end..];
            let segment_starts = rest.match_indices('/').map(|(index, _)| head_end + index);
            let char_starts = rest.char_indices().map(|(index, _)| head_end + index);
            let tail_width = available - line.x_for_index(head_end);
            let start = find_suffix_start(line, tail_width, segment_starts.chain(char_starts))
                .unwrap_or(path.len());
            format!("{}{ELLIPSIS}{}", &path[..head_end], &path[start..])
        })
        .unwrap_or_else(|| format_end(path, line, available))
}

fn shape_text(
    text: SharedString,
    layout: &PathLabelLayout,
    dir_color: Option<Hsla>,
    window: &Window,
) -> ShapedLine {
    let runs = build_runs(&text, &layout.run, dir_color);
    window
        .text_system()
        .shape_line(text, layout.font_size, &runs, None)
}

impl Element for PathLabel {
    type RequestLayoutState = PathLabelLayout;
    type PrepaintState = ShapedLine;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        _: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let text_style = window.text_style();
        let font_size = text_style.font_size.to_pixels(window.rem_size());
        let line_height = text_style
            .line_height
            .to_pixels(font_size.into(), window.rem_size());
        let run = text_style.to_run(self.path.len());
        let full_line = window.text_system().shape_line(
            self.path.clone(),
            font_size,
            &build_runs(&self.path, &run, self.dir_color),
            None,
        );
        let full_width = full_line.width.ceil();
        let layout_id = window
            .request_measured_layout(Default::default(), move |known, _, _, _| {
                size(known.width.unwrap_or(full_width), line_height)
            });
        let layout = PathLabelLayout {
            full_line,
            run,
            font_size,
            line_height,
        };
        (layout_id, layout)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _: &mut App,
    ) -> Self::PrepaintState {
        if layout.full_line.width <= bounds.size.width {
            return layout.full_line.clone();
        }
        let ellipsis_width = shape_text(ELLIPSIS.into(), layout, None, window).width;
        let available = bounds.size.width - ellipsis_width;
        let format = match self.ellipsis {
            Ellipsis::Start => format_start,
            Ellipsis::Middle => format_middle,
            Ellipsis::End => format_end,
        };
        shape_text(
            format(&self.path, &layout.full_line, available).into(),
            layout,
            self.dir_color,
            window,
        )
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        layout: &mut Self::RequestLayoutState,
        line: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        line.paint(
            bounds.origin,
            layout.line_height,
            TextAlign::Left,
            None,
            window,
            cx,
        )
        .ok();
    }
}
