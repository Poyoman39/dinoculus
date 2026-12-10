use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    AnyElement, Context, Corner, Div, FontWeight, ImgResourceLoader, IntoElement, ObjectFit,
    ParentElement, Resource, Stateful, Styled, StyledImage, Window, anchored, deferred, div, img,
    point, prelude::*, px, rgb, rgba,
};

use crate::attention::HunkScore;
use crate::badge::{BADGE_TEXT, Tag};
use crate::button::{ButtonSize, render_button};
use crate::review::{ReviewView, Row, get_hunk_key};
use crate::scrollbar::SCROLLBAR_GUTTER;
use crate::sidebar::render_diff_stat;
use crate::theme::{self, Palette};
const ATTENTION_BAR_WIDTH: f32 = 4.;
const ATTENTION_SEGMENTS: usize = 3;
const ATTENTION_HINT: &str = "Hunks scored for review attention. Grey band: stronger = look closer. It highlights only; you judge.";
const PREVIEW_HEIGHT: f32 = 360.;
pub const VIEWED_OPACITY: f32 = 0.5;
pub const PULSE_DURATION: Duration = Duration::from_millis(600);
const FIRST_FILE_HEADER_TOP_PADDING: f32 = 8.;
const FILE_HEADER_TOP_PADDING: f32 = 16.;
const STICKY_HEADER_TOP_PADDING: f32 = 4.;

impl ReviewView {
    pub fn render_row(
        &self,
        row: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kind = self.rows.get(row).copied();
        if let Some(trace) = &self.trace {
            trace.count_row(describe_row(kind));
        }
        let palette = theme::active(cx);
        let element = match kind {
            Some(Row::File(file)) => {
                self.render_file_header(file, get_header_top_padding(file), palette, cx)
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
            Some(Row::Comment(anchor)) => self.render_inline_comment(row, anchor, palette, cx),
            Some(Row::Editor) => self.render_editor(palette, cx),
            None => div().into_any_element(),
        };
        self.wrap_dimmed_row(row, kind, element, cx)
    }

    pub fn render_sticky_header(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (header, file) = self.find_top_header()?;
        let top = self.list_state.logical_scroll_top();
        let scrolled_past = header < top.item_ix
            || (header == top.item_ix
                && top.offset_in_item
                    >= px(get_header_top_padding(file) - STICKY_HEADER_TOP_PADDING));
        if !scrolled_past {
            return None;
        }
        let viewport_top = self.list_state.viewport_bounds().top();
        let offset = self
            .find_next_header(header)
            .and_then(|next| self.list_state.bounds_for_item(next))
            .map_or(px(0.), |next| {
                let sticky_height =
                    next.size.height - px(FILE_HEADER_TOP_PADDING) + px(STICKY_HEADER_TOP_PADDING);
                let pushed =
                    next.top() - viewport_top + px(FILE_HEADER_TOP_PADDING) - sticky_height;
                pushed.min(px(0.))
            });
        Some(
            div()
                .absolute()
                .top(offset)
                .left_0()
                .right_0()
                .bg(rgb(palette.card))
                .block_mouse_except_scroll()
                .child(self.render_file_header(file, STICKY_HEADER_TOP_PADDING, palette, cx))
                .into_any_element(),
        )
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
        div()
            .px(px(SCROLLBAR_GUTTER))
            .pt(px(top_padding))
            .pb_1()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .pl_1p5()
                    .pr_1()
                    .py_1()
                    .rounded_lg()
                    .bg(rgb(palette.surface))
                    .border_1()
                    .border_color(rgb(palette.border_muted))
                    .text_size(px(12.))
                    .child(
                        div()
                            .id(("collapse-file", file))
                            .flex_none()
                            .w(px(20.))
                            .h(px(20.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_md()
                            .cursor_pointer()
                            .text_color(rgb(palette.text_faint))
                            .hover(|style| style.bg(rgb(palette.hover)))
                            .on_click(cx.listener(move |view, _, _, cx| {
                                view.toggle_file_collapsed(file, cx)
                            }))
                            .child(if collapsed { "▸" } else { "▾" }),
                    )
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
                                    .truncate()
                                    .font_family(theme::MONO_FONT)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(diff.path.clone()),
                            )
                            .when(!diff.binary, |title| {
                                title.children(render_diff_stat(diff.added, diff.removed, palette))
                            })
                            .when(diff.hunks.is_empty(), |title| {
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

    pub fn render_attention_bar(
        &self,
        row: usize,
        file: usize,
        hunk: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let key = (file, hunk);
        self.attention_scores.get(&key).map(|&scored| {
            let hovered = self
                .attention_hovered
                .and_then(|hovered_row| self.rows.get(hovered_row).copied())
                .and_then(get_hunk_key)
                == Some(key);
            div()
                .id(("attention-band", row))
                .absolute()
                .left_0()
                .top_0()
                .h_full()
                .w(px(ATTENTION_BAR_WIDTH))
                .bg(if hovered {
                    rgb(palette.text_muted)
                } else {
                    rgba(scored.level.to_rgba(palette.text_muted))
                })
                .on_hover(cx.listener(move |view, hovered: &bool, _, cx| {
                    view.hover_attention(row, *hovered, cx)
                }))
                .when(self.attention_hovered == Some(row), |band| {
                    band.child(render_attention_tooltip(scored, palette))
                })
        })
    }
}

fn get_header_top_padding(file: usize) -> f32 {
    if file == 0 {
        FIRST_FILE_HEADER_TOP_PADDING
    } else {
        FILE_HEADER_TOP_PADDING
    }
}

fn render_attention_tooltip(scored: HunkScore, palette: &Palette) -> impl IntoElement {
    let filled = scored.level.count_filled_segments();
    deferred(
        anchored()
            .anchor(Corner::TopLeft)
            .offset(point(px(ATTENTION_BAR_WIDTH + 8.), px(0.)))
            .snap_to_window_with_margin(px(8.))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .px_2()
                    .py_1p5()
                    .rounded(px(6.))
                    .border_1()
                    .border_color(rgb(palette.border))
                    .bg(rgb(palette.card))
                    .shadow_md()
                    .text_size(px(12.))
                    .text_color(rgb(palette.text))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(format!(
                        "Attention: {} · {}%",
                        scored.level.get_label(),
                        scored.get_percent()
                    )))
                    .child(
                        div()
                            .flex()
                            .gap_1()
                            .children((0..ATTENTION_SEGMENTS).map(|segment| {
                                div().w(px(16.)).h(px(4.)).rounded_full().bg(rgb(
                                    if segment < filled {
                                        palette.text_muted
                                    } else {
                                        palette.border
                                    },
                                ))
                            })),
                    )
                    .child(
                        div()
                            .w(px(240.))
                            .text_color(rgb(palette.text_muted))
                            .child(ATTENTION_HINT),
                    ),
            ),
    )
    .with_priority(1)
}

pub fn render_badge_chip(
    tag: Tag,
    selected: bool,
    enabled: bool,
    palette: &Palette,
) -> Stateful<Div> {
    render_button(tag.name, ButtonSize::Small, enabled, palette)
        .child(tag.name)
        .when(selected, |chip| {
            chip.bg(rgb(tag.color))
                .text_color(rgb(BADGE_TEXT))
                .hover(move |style| style.bg(rgb(tag.color)))
        })
}

fn render_viewed_toggle(
    file: usize,
    viewed: bool,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> impl IntoElement {
    let box_color = if viewed {
        palette.accent
    } else {
        palette.text_faint
    };
    render_button(("viewed-file", file), ButtonSize::Small, true, palette)
        .on_click(cx.listener(move |view, _, _, cx| view.toggle_file_viewed(file, cx)))
        .child(
            div()
                .size(px(12.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .border_1()
                .border_color(rgb(box_color))
                .when(viewed, |check| {
                    check
                        .bg(rgb(palette.accent))
                        .text_color(rgb(palette.card))
                        .text_size(px(9.))
                        .child("✓")
                }),
        )
        .child("Viewed")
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
                .text_size(px(11.))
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
                .text_size(px(11.))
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
        Some(Row::Comment(_)) => "comment",
        Some(Row::Editor) => "editor",
        None => "none",
    }
}
