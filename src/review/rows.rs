use std::path::Path;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, Div, ElementId, FontWeight, ImgResourceLoader, IntoElement, ObjectFit,
    ParentElement, Resource, SharedString, Stateful, Styled, StyledImage, Window, div, img,
    prelude::*, px, rgb,
};

use gpui_component::Icon;

use crate::button::{ButtonSize, render_button};
use crate::file_icons::get_file_icon;
use crate::review::guided::BUTTON_INSET;
use crate::review::path_label::{Ellipsis, build_path_tooltip, render_path_label};
use crate::review::tree_card::render_diff_stat;
use crate::review::{ReviewView, Row};
use crate::scrollbar::SCROLLBAR_GUTTER;
use crate::text_zoom::{self, scaled_px};
use crate::theme::{self, Palette, VIEWED_OPACITY};

const PREVIEW_HEIGHT: f32 = 360.;
const FIRST_FILE_HEADER_TOP_PADDING: f32 = 8.;
const FILE_HEADER_TOP_PADDING: f32 = 16.;
const STICKY_HEADER_TOP_PADDING: f32 = 4.;
const CHEVRON_GLYPH_RAISE: f32 = 1.5;

impl ReviewView {
    pub(super) fn render_row(
        &self,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = self.rows.get(row).copied();
        if let Some(trace) = &self.trace {
            trace.count_row(describe_row(kind));
        }
        let palette = theme::get_palette(cx);
        let element = match kind {
            Some(Row::File(file)) => {
                self.render_file_header(file, self.get_file_row_padding(row, file), palette, cx)
            }
            Some(Row::Preview(file)) => self.render_preview(file, palette, window, cx),
            Some(Row::Hunk(file, hunk)) => self.render_hunk_header(row, file, hunk, palette, cx),
            Some(Row::Line(anchor)) => self.render_line(row, anchor, palette, cx),
            Some(Row::Expanded(file, gap, line)) => {
                self.render_expanded_line(file, gap, line, palette)
            }
            Some(Row::Tail(file)) => {
                let gap = self.review.files[file].hunks.len();
                self.render_gap_row(row, file, gap, palette, cx)
                    .into_any_element()
            }
            Some(Row::Thread(thread)) => self.render_inline_thread(row, thread, palette, cx),
            Some(Row::ResolvedThread(thread)) => {
                self.render_resolved_thread(row, thread, palette, cx)
            }
            Some(Row::UnplacedThreads(file)) => {
                self.render_unplaced_threads(row, file, palette, cx)
            }
            Some(Row::Comment(anchor)) => self.render_inline_comment(row, anchor, palette, cx),
            Some(Row::Editor) => self.render_editor(palette, cx),
            Some(Row::Step(file)) => self.render_step_row(file, palette, cx),
            None => div().into_any_element(),
        };
        self.wrap_dimmed_row(
            row,
            kind,
            self.wrap_sliding_row(row, element, palette),
            window,
            cx,
        )
    }

    pub(super) fn render_sticky_header(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let pinned_step = self.find_pinned_step();
        let step_height = pinned_step.map_or(px(0.), |step| step.height);
        let top = self.list_state.logical_scroll_top();
        let viewport_top = self.list_state.viewport_bounds().top();
        let get_row_top = |row: usize| {
            self.list_state
                .bounds_for_item(row)
                .map(|bounds| bounds.top() - viewport_top)
        };
        let file_header = self.find_top_header().filter(|(header, file)| {
            *header < top.item_ix
                || get_row_top(*header).is_some_and(|row_top| {
                    row_top
                        + px(self.get_file_row_padding(*header, *file)
                            - text_zoom::scale(STICKY_HEADER_TOP_PADDING))
                        <= step_height
                })
        });
        if pinned_step.is_none() && file_header.is_none() {
            return None;
        }
        let stack_limit = pinned_step
            .and_then(|step| step.next_row)
            .filter(|next| self.is_row_in_reach(*next))
            .and_then(get_row_top);
        let step_part = pinned_step.map(|step| self.render_step_row(step.file, palette, cx));
        let file_part = file_header.map(|(header, file)| {
            let file_limit = self
                .find_next_header(header)
                .filter(|next| self.is_row_in_reach(*next))
                .and_then(get_row_top)
                .map(|next_top| {
                    (next_top + scaled_px(FILE_HEADER_TOP_PADDING) - step_height).max(px(0.))
                });
            div()
                .flex_none()
                .flex()
                .flex_col()
                .justify_end()
                .overflow_hidden()
                .when_some(file_limit, |part, limit| part.max_h(limit))
                .child(self.render_file_header(
                    file,
                    text_zoom::scale(STICKY_HEADER_TOP_PADDING),
                    palette,
                    cx,
                ))
        });
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .flex()
                .flex_col()
                .justify_end()
                .overflow_hidden()
                .when_some(stack_limit, |stack, limit| stack.max_h(limit))
                .bg(rgb(palette.card))
                .block_mouse_except_scroll()
                .children(step_part)
                .children(file_part)
                .into_any_element(),
        )
    }

    fn get_file_row_padding(&self, row: usize, file: usize) -> f32 {
        if row > 0 && matches!(self.rows.get(row - 1), Some(Row::Step(_))) {
            text_zoom::scale(BUTTON_INSET)
        } else {
            text_zoom::scale(get_header_top_padding(file))
        }
    }

    fn render_file_header(
        &self,
        file: usize,
        top_padding: f32,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let diff = &self.review.files[file];
        let collapsed = self.collapsed_files.contains(&diff.path);
        let viewed = self.viewed_files.contains(&diff.path);
        let (icon, color) = get_file_icon(&diff.path);
        div()
            .px(px(SCROLLBAR_GUTTER))
            .pt(px(top_padding))
            .pb(scaled_px(4.))
            .child(
                div()
                    .id(("collapse-file", file))
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl_1p5()
                    .pr_1()
                    .py(scaled_px(4.))
                    .rounded_lg()
                    .bg(rgb(palette.surface))
                    .border_1()
                    .border_color(rgb(palette.border_muted))
                    .text_size(scaled_px(12.))
                    .cursor_pointer()
                    .on_click(
                        cx.listener(move |view, _, _, cx| view.toggle_file_collapsed(file, cx)),
                    )
                    .child(render_collapse_chevron(collapsed, palette))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .gap_3()
                            .when(viewed, |title| title.opacity(VIEWED_OPACITY))
                            .child(
                                div()
                                    .min_w_0()
                                    .flex()
                                    .items_center()
                                    .gap_1p5()
                                    .child(
                                        Icon::empty()
                                            .path(icon)
                                            .flex_none()
                                            .size(px(13.))
                                            .text_color(rgb(color)),
                                    )
                                    .child(
                                        div()
                                            .id(("file-path", file))
                                            .min_w_0()
                                            .font_family(theme::MONO_FONT)
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .tooltip(build_path_tooltip(
                                                diff.path.clone(),
                                                rgb(palette.text_muted).into(),
                                            ))
                                            .child(
                                                render_path_label(
                                                    diff.path.clone(),
                                                    Ellipsis::Start,
                                                )
                                                .dir_color(rgb(palette.text_muted)),
                                            ),
                                    ),
                            )
                            .when(!diff.binary && !self.review.folder, |title| {
                                title.children(render_diff_stat(diff.added, diff.removed, palette))
                            })
                            .when(diff.hunks.is_empty() && !self.review.folder, |title| {
                                title.child(
                                    div()
                                        .text_color(rgb(palette.text_muted))
                                        .child("no text changes"),
                                )
                            }),
                    )
                    .child(render_viewed_toggle(file, viewed, palette, cx)),
            )
            .into_any_element()
    }

    fn render_preview(
        &self,
        file: usize,
        palette: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(preview) = self.review.previews.get(file).and_then(Option::as_ref) else {
            return div().into_any_element();
        };
        let panes: Vec<(&'static str, &Arc<Path>)> = match (&preview.old, &preview.new) {
            (Some(old), Some(new)) => vec![("Before", old), ("After", new)],
            (None, Some(new)) => vec![("Added", new)],
            (Some(old), None) => vec![("Deleted", old)],
            (None, None) => Vec::new(),
        };
        div()
            .px(px(SCROLLBAR_GUTTER))
            .pb_2()
            .flex()
            .justify_center()
            .gap_2()
            .children(
                panes
                    .into_iter()
                    .map(|(label, path)| render_image_pane(label, path, palette, window, cx)),
            )
            .into_any_element()
    }
}

pub(super) fn render_collapse_chevron(collapsed: bool, palette: &Palette) -> Div {
    div()
        .flex_none()
        .w(scaled_px(20.))
        .h(scaled_px(20.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_md()
        .text_color(rgb(palette.text_faint))
        .text_size(scaled_px(theme::CHEVRON_SIZE))
        .hover(|style| style.bg(rgb(palette.hover)))
        .child(
            div()
                .relative()
                .top(scaled_px(-CHEVRON_GLYPH_RAISE))
                .child(if collapsed { "▸" } else { "▾" }),
        )
}

pub(super) fn get_header_top_padding(file: usize) -> f32 {
    if file == 0 {
        FIRST_FILE_HEADER_TOP_PADDING
    } else {
        FILE_HEADER_TOP_PADDING
    }
}

fn render_viewed_toggle(
    file: usize,
    viewed: bool,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> impl IntoElement {
    render_viewed_button(
        ("viewed-file", file),
        ButtonSize::Small,
        viewed,
        "Viewed",
        palette,
    )
    .on_click(cx.listener(move |view, _, _, cx| {
        cx.stop_propagation();
        view.toggle_file_viewed(file, cx)
    }))
}

pub(super) fn render_viewed_button(
    id: impl Into<ElementId>,
    size: ButtonSize,
    viewed: bool,
    label: impl Into<SharedString>,
    palette: &Palette,
) -> Stateful<Div> {
    let box_color = if viewed {
        palette.accent
    } else {
        palette.text_faint
    };
    let compact = matches!(size, ButtonSize::Compact);
    render_button(id, size, true, palette)
        .child(
            div()
                .size(scaled_px(if compact { 10. } else { 12. }))
                .flex()
                .items_center()
                .justify_center()
                .rounded(scaled_px(3.))
                .border_1()
                .border_color(rgb(box_color))
                .when(viewed, |check| {
                    check
                        .bg(rgb(palette.accent))
                        .text_color(rgb(palette.card))
                        .text_size(scaled_px(if compact { 8. } else { 9. }))
                        .child("✓")
                }),
        )
        .child(label.into())
}

fn render_image_pane(
    label: &'static str,
    path: &Arc<Path>,
    palette: &Palette,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> AnyElement {
    let dimensions = (path.extension().is_none_or(|extension| extension != "svg"))
        .then(|| window.get_asset::<ImgResourceLoader>(&Resource::Path(path.clone()), cx))
        .flatten()
        .and_then(Result::ok)
        .map(|image| {
            let size = image.size(0);
            format!("{}×{}", size.width.0, size.height.0)
        });
    div()
        .min_w_0()
        .flex()
        .flex_col()
        .items_center()
        .gap_1()
        .child(
            div()
                .text_size(scaled_px(11.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(rgb(palette.text_muted))
                .child(label),
        )
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .p_2()
                .rounded_md()
                .bg(rgb(palette.inset))
                .border_1()
                .border_color(rgb(palette.border_muted))
                .child(
                    img(path.clone())
                        .max_w_full()
                        .max_h(px(PREVIEW_HEIGHT))
                        .object_fit(ObjectFit::Contain),
                ),
        )
        .children(dimensions.map(|dimensions| {
            div()
                .text_size(scaled_px(11.))
                .text_color(rgb(palette.text_faint))
                .child(dimensions)
        }))
        .into_any_element()
}

fn describe_row(row: Option<Row>) -> &'static str {
    match row {
        Some(Row::File(_)) => "file",
        Some(Row::Preview(_)) => "preview",
        Some(Row::Hunk(..)) => "hunk",
        Some(Row::Line(_)) => "line",
        Some(Row::Expanded(..)) => "expanded",
        Some(Row::Tail(_)) => "tail",
        Some(Row::Thread(_)) => "thread",
        Some(Row::ResolvedThread(_)) => "resolved thread",
        Some(Row::UnplacedThreads(_)) => "unplaced threads",
        Some(Row::Comment(_)) => "comment",
        Some(Row::Editor) => "editor",
        Some(Row::Step(_)) => "step",
        None => "none",
    }
}
