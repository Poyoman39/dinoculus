use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, InspectorElementId, IntoElement, LayoutId,
    Pixels, ShapedLine, SharedString, TextRun, Window, size,
};

const ELLIPSIS: &str = "…";

pub struct PathLabel {
    path: SharedString,
}

pub struct PathLabelLayout {
    full_line: ShapedLine,
    run: TextRun,
    font_size: Pixels,
    line_height: Pixels,
}

pub fn render_path_label(path: SharedString) -> PathLabel {
    PathLabel { path }
}

fn shape_text(text: SharedString, layout: &PathLabelLayout, window: &Window) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        ..layout.run.clone()
    };
    window
        .text_system()
        .shape_line(text, layout.font_size, &[run], None)
}

impl IntoElement for PathLabel {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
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
            std::slice::from_ref(&run),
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
        let full_width = layout.full_line.width;
        if full_width <= bounds.size.width {
            return layout.full_line.clone();
        }
        let ellipsis_width = shape_text(ELLIPSIS.into(), layout, window).width;
        let suffix_width = bounds.size.width - ellipsis_width;
        let start = self
            .path
            .char_indices()
            .map(|(index, _)| index)
            .find(|&index| full_width - layout.full_line.x_for_index(index) <= suffix_width)
            .unwrap_or(self.path.len());
        shape_text(
            format!("{ELLIPSIS}{}", &self.path[start..]).into(),
            layout,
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
        line.paint(bounds.origin, layout.line_height, window, cx)
            .ok();
    }
}
