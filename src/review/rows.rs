use std::collections::HashMap;
use std::ops::Range;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use cpui::{Bitmap, CursorIcon, Font, FontWeight, Rect, Response, Ui};
use resvg::{tiny_skia, usvg};

use crate::button::{ButtonSize, show_button};
use crate::file_icons::show_file_icon;
use crate::review::diff_lines::{self, LINE_HEIGHT};
use crate::review::dim::DIM_OPACITY;
use crate::review::guided::{self, BUTTON_INSET};
use crate::review::path_label::{Ellipsis, show_path_label, show_path_tooltip};
use crate::review::tree_card::show_diff_stat;
use crate::review::{ReviewView, Row, RowScroll, inline_notes, thread_markers};
use crate::scrollbar::{SCROLLBAR_GUTTER, show_scrollbar_marks};
use crate::theme::{self, Palette, VIEWED_OPACITY};

const PREVIEW_HEIGHT: f32 = 360.;
const FIRST_FILE_HEADER_TOP_PADDING: f32 = 8.;
const FILE_HEADER_TOP_PADDING: f32 = 16.;
const STICKY_HEADER_TOP_PADDING: f32 = 4.;
const CHEVRON_GLYPH_RAISE: f32 = 1.5;
const VISIBLE_SLACK: f32 = 0.5;
const FILE_HEADER_BOTTOM_PADDING: f32 = 4.;
const FILE_HEADER_GAP: f32 = 8.;
const FILE_HEADER_LEFT_PADDING: f32 = 6.;
const FILE_HEADER_RIGHT_PADDING: f32 = 4.;
const FILE_HEADER_VERTICAL_PADDING: f32 = 4.;
const FILE_HEADER_TEXT_SIZE: f32 = 12.;
const FILE_TITLE_GAP: f32 = 12.;
const FILE_NAME_GAP: f32 = 6.;
const CHEVRON_BOX: f32 = 20.;
const CHECK_RADIUS: f32 = 3.;
const PREVIEW_GAP: f32 = 8.;
const PREVIEW_BOTTOM_PADDING: f32 = 8.;
const PREVIEW_LABEL_GAP: f32 = 4.;
const PREVIEW_FRAME_PADDING: f32 = 8.;
const PREVIEW_TEXT_SIZE: f32 = 11.;

type RowKeys = (Rc<[f32]>, Rc<[Row]>);

#[derive(Default)]
pub(super) struct DiffUi {
    row_keys: Option<RowKeys>,
    laying: Vec<(usize, Rect)>,
    laid_rows: Vec<(usize, Range<f32>)>,
    laid_offset: f32,
    images: HashMap<Arc<Path>, Option<PreviewImage>>,
}

#[derive(Clone)]
struct PreviewImage {
    bitmap: Bitmap,
    size: (f32, f32),
    pixels: Option<(u32, u32)>,
}

struct FileHeaderHits {
    toggles: [Response; 3],
    viewed: Response,
}

impl DiffUi {
    pub(super) fn find_laid_row(&self, row: usize) -> Option<Range<f32>> {
        self.laid_rows
            .binary_search_by_key(&row, |(laid, _)| *laid)
            .ok()
            .map(|index| self.laid_rows[index].1.clone())
    }

    fn get_row_keys(&mut self, rows: &[Row], tops: &Rc<[f32]>) -> Rc<[Row]> {
        match &self.row_keys {
            Some((cached, keys)) if Rc::ptr_eq(cached, tops) => keys.clone(),
            _ => {
                let keys: Rc<[Row]> = rows.into();
                self.row_keys = Some((tops.clone(), keys.clone()));
                keys
            }
        }
    }

    fn settle_rows(&mut self, list_top: f32, offset: f32) {
        let shift = offset - self.laid_offset;
        self.laid_offset = offset;
        self.laid_rows.clear();
        self.laid_rows
            .extend(
                self.laying
                    .iter()
                    .filter(|(_, rect)| rect.h > 0.)
                    .map(|(row, rect)| {
                        let top = rect.y - list_top - shift;
                        (*row, top..top + rect.h)
                    }),
            );
    }

    fn find_visible_rows(&self, viewport: f32) -> Range<usize> {
        self.laid_rows
            .iter()
            .filter(|(_, span)| {
                span.start >= -VISIBLE_SLACK && span.end <= viewport + VISIBLE_SLACK
            })
            .fold(None, |visible: Option<Range<usize>>, (row, _)| {
                Some(visible.map_or(*row..row + 1, |visible| visible.start..row + 1))
            })
            .unwrap_or(0..0)
    }

    fn load_image(&mut self, path: &Arc<Path>, scale: f32) -> Option<PreviewImage> {
        self.images
            .entry(path.clone())
            .or_insert_with(|| decode_image(path, scale))
            .clone()
    }
}

impl ReviewView {
    fn get_file_row_padding(&self, row: usize, file: usize) -> f32 {
        if row > 0 && matches!(self.rows.get(row - 1), Some(Row::Step(_))) {
            BUTTON_INSET
        } else {
            get_header_top_padding(file)
        }
    }

    fn describe_empty_diff(&self) -> String {
        if self.search.filtering {
            "No results".to_string()
        } else if self.review.folder {
            "No files".to_string()
        } else {
            format!("No changes against {}", self.review.refs.base)
        }
    }

    fn is_reachable_header(&self, row: usize) -> Option<f32> {
        Some(row)
            .filter(|row| self.is_row_in_reach(*row))
            .and_then(|row| self.diff_ui.find_laid_row(row))
            .map(|span| span.start)
    }
}

pub(super) fn show_diff(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let palette = theme::get_palette(ui);
    view.track_command(ui.input().command);
    if view.rows.is_empty() {
        ui.column().fill().center().children(|ui| {
            ui.text(view.describe_empty_diff())
                .text_color(theme::rgb(palette.text_muted));
        });
        return;
    }
    ui.stack().fill().children(|ui| {
        let keys = view.diff_ui.get_row_keys(&view.rows, &view.row_tops);
        view.diff_ui.laying.clear();
        let list = ui.key(view.search.filtering, |ui| {
            ui.list(view.rows.len())
                .estimated_row_height(LINE_HEIGHT)
                .fill()
                .row_key(move |index| keys.get(index).copied())
                .show(|ui, row| show_row(view, ui, row))
        });
        let metrics = ui.scroll_metrics(&list);
        view.diff_ui
            .settle_rows(list.rect().y, metrics.map_or(0., |metrics| metrics.offset));
        let viewport = metrics.map_or(0., |metrics| metrics.viewport);
        (view.diff_scroll.top, view.diff_scroll.top_offset) = ui.top_row(&list);
        view.diff_scroll.viewport = viewport;
        view.diff_scroll.visible = view.diff_ui.find_visible_rows(viewport);
        match view.diff_scroll.request.take() {
            Some(RowScroll::Top(row, offset)) => ui.set_top_row(&list, row, offset),
            Some(RowScroll::Reveal(row)) => ui.scroll_to_row(&list, row),
            None => {}
        }
        if ui.input().released {
            view.cancel_selection();
            view.release_text_selection();
        }
        show_sticky_header(view, ui, palette);
        view.cache_search_marks();
        show_scrollbar_marks(ui, &view.build_attention_marks(palette));
        show_scrollbar_marks(ui, &view.build_search_marks(palette));
        show_scrollbar_marks(ui, &view.build_cursor_marks(palette));
        show_scrollbar_marks(ui, &view.build_comment_marks(palette));
    });
}

fn show_row(view: &mut ReviewView, ui: &mut Ui<'_>, row: usize) {
    let palette = theme::get_palette(ui);
    let kind = view.rows.get(row).copied();
    let dim = if view.is_row_dimmed(kind) {
        DIM_OPACITY
    } else {
        1.
    };
    let slide = view.get_row_slide(row);
    let (_, response) = ui
        .column()
        .w_fill()
        .opacity(dim * slide.as_ref().map_or(1., |slide| slide.opacity))
        .when_some(slide, |wrapper, slide| {
            wrapper
                .offset(0, slide.offset)
                .when(slide.covers, |wrapper| wrapper.bg(theme::rgb(palette.card)))
        })
        .children_with_response(|ui| show_row_content(view, ui, row, kind));
    view.diff_ui.laying.push((row, response.rect()));
    let before = view.dimming;
    view.set_hovered_row(row, response.hovered());
    if view.dimming != before {
        ui.request_repaint();
    }
}

fn show_row_content(view: &mut ReviewView, ui: &mut Ui<'_>, row: usize, kind: Option<Row>) {
    match kind {
        Some(Row::Step(file)) => guided::show_step_row(view, ui, file),
        Some(Row::Thread(thread)) => inline_notes::show_inline_thread(view, ui, thread),
        Some(Row::ResolvedThread(thread)) => inline_notes::show_resolved_thread(view, ui, thread),
        Some(Row::Comment(anchor)) => inline_notes::show_inline_comment(view, ui, anchor),
        Some(Row::Editor) => inline_notes::show_editor(view, ui),
        Some(Row::UnplacedThreads(file)) => {
            thread_markers::show_unplaced_threads(view, ui, row, file)
        }
        Some(Row::File(file)) => {
            let padding = view.get_file_row_padding(row, file);
            show_file_header(view, ui, file, padding);
        }
        Some(Row::Preview(file)) => show_preview(view, ui, file),
        Some(Row::Hunk(file, hunk)) => diff_lines::show_gap_row(view, ui, row, file, hunk),
        Some(Row::Line(anchor)) => diff_lines::show_line(view, ui, row, anchor),
        Some(Row::Expanded(file, gap, line)) => {
            diff_lines::show_expanded_line(view, ui, file, gap, line)
        }
        Some(Row::Tail(file)) => {
            let gap = view.review.files[file].hunks.len();
            diff_lines::show_gap_row(view, ui, row, file, gap);
        }
        None => {}
    }
}

fn show_sticky_header(view: &mut ReviewView, ui: &mut Ui<'_>, palette: &Palette) {
    let pinned = view.find_pinned_step();
    let step_height = pinned.as_ref().map_or(0., |step| step.height);
    let top = view.diff_scroll.top;
    let file_header = view.find_top_header().filter(|(header, file)| {
        *header < top
            || view.diff_ui.find_laid_row(*header).is_some_and(|span| {
                span.start + view.get_file_row_padding(*header, *file) - STICKY_HEADER_TOP_PADDING
                    <= step_height
            })
    });
    if pinned.is_none() && file_header.is_none() {
        return;
    }
    let stack_limit = pinned
        .as_ref()
        .and_then(|step| step.next_row)
        .and_then(|next| view.is_reachable_header(next));
    let file_limit = file_header
        .and_then(|(header, _)| view.find_next_header(header))
        .and_then(|next| view.is_reachable_header(next))
        .map(|next_top| next_top + FILE_HEADER_TOP_PADDING - step_height);
    let step_file = pinned.map(|step| step.file);
    ui.column()
        .absolute()
        .top(0)
        .left(0)
        .right(0)
        .justify_end()
        .bg(theme::rgb(palette.card))
        .when_some(stack_limit, |stack, limit| {
            stack.max_h(limit.max(0.)).overflow_hidden()
        })
        .children_with_response(|ui| {
            if let Some(file) = step_file {
                guided::show_step_row(view, ui, file);
            }
            if let Some((_, file)) = file_header {
                ui.column()
                    .w_fill()
                    .justify_end()
                    .when_some(file_limit, |part, limit| {
                        part.max_h(limit.max(0.)).overflow_hidden()
                    })
                    .children(|ui| show_file_header(view, ui, file, STICKY_HEADER_TOP_PADDING));
            }
        });
}

fn show_file_header(view: &mut ReviewView, ui: &mut Ui<'_>, file: usize, top_padding: f32) {
    let palette = theme::get_palette(ui);
    let diff = &view.review.files[file];
    let path = diff.path.clone();
    let collapsed = view.collapsed_files.contains(&path);
    let viewed = view.viewed_files.contains(&path);
    let stat = (!diff.binary && !view.review.folder).then_some((diff.added, diff.removed));
    let unchanged = diff.hunks.is_empty() && !view.review.folder;
    let hits = ui
        .column()
        .w_fill()
        .px(SCROLLBAR_GUTTER)
        .pt(top_padding)
        .pb(FILE_HEADER_BOTTOM_PADDING)
        .children(|ui| {
            let (hits, header) = ui
                .row()
                .w_fill()
                .items_center()
                .gap(FILE_HEADER_GAP)
                .pl(FILE_HEADER_LEFT_PADDING)
                .pr(FILE_HEADER_RIGHT_PADDING)
                .py(FILE_HEADER_VERTICAL_PADDING)
                .rounded_lg()
                .bg(theme::rgb(palette.surface))
                .border(1, theme::rgb(palette.border_muted))
                .text_size(FILE_HEADER_TEXT_SIZE)
                .children_with_response(|ui| {
                    let (_, chevron) = ui
                        .row()
                        .size(CHEVRON_BOX, CHEVRON_BOX)
                        .center()
                        .rounded_md()
                        .text_color(theme::rgb(palette.text_faint))
                        .hover(|style| style.bg(theme::rgb(palette.hover)))
                        .children_with_response(|ui| show_collapse_chevron(ui, collapsed));
                    let label = ui
                        .row()
                        .w_fill()
                        .items_center()
                        .gap(FILE_TITLE_GAP)
                        .when(viewed, |title| title.opacity(VIEWED_OPACITY))
                        .children(|ui| {
                            let label = ui
                                .row()
                                .w_fill()
                                .items_center()
                                .gap(FILE_NAME_GAP)
                                .children(|ui| {
                                    show_file_icon(ui, &path);
                                    let (_, label) =
                                        ui.row().w_fill().children_with_response(|ui| {
                                            show_path_label(
                                                ui,
                                                &path,
                                                Ellipsis::Start,
                                                Font::mono(FILE_HEADER_TEXT_SIZE)
                                                    .weight(FontWeight::SEMIBOLD),
                                                Some(theme::rgb(palette.text_muted)),
                                            );
                                        });
                                    show_path_tooltip(ui, &label, &path);
                                    label
                                });
                            if let Some((added, removed)) = stat {
                                show_diff_stat(ui, added, removed);
                            }
                            if unchanged {
                                ui.text("no text changes")
                                    .text_color(theme::rgb(palette.text_muted));
                            }
                            label
                        });
                    let viewed = show_viewed_button(ui, ButtonSize::Small, viewed, "Viewed");
                    (chevron, label, viewed)
                });
            let (chevron, label, viewed) = hits;
            FileHeaderHits {
                toggles: [header, chevron, label],
                viewed,
            }
        });
    if hits.viewed.clicked() {
        view.toggle_file_viewed(file);
    } else if hits.toggles.iter().any(Response::clicked) {
        view.toggle_file_collapsed(file);
    }
    if hits.toggles.iter().any(Response::hovered) {
        ui.set_cursor(CursorIcon::Pointer);
    }
}

fn show_preview(view: &mut ReviewView, ui: &mut Ui<'_>, file: usize) {
    let Some(preview) = view.review.previews.get(file).and_then(Option::as_ref) else {
        return;
    };
    let panes = match (&preview.old, &preview.new) {
        (Some(old), Some(new)) => [Some(("Before", old.clone())), Some(("After", new.clone()))],
        (None, Some(new)) => [Some(("Added", new.clone())), None],
        (Some(old), None) => [Some(("Deleted", old.clone())), None],
        (None, None) => [None, None],
    };
    let count = panes.iter().flatten().count();
    let palette = theme::get_palette(ui);
    let scale = ui.scale_factor();
    ui.row()
        .w_fill()
        .px(SCROLLBAR_GUTTER)
        .pb(PREVIEW_BOTTOM_PADDING)
        .justify_center()
        .items_start()
        .gap(PREVIEW_GAP)
        .children(|ui| {
            let room = ui.available_width() - PREVIEW_GAP * count.saturating_sub(1) as f32;
            let pane_width = room / count.max(1) as f32 - 2. * PREVIEW_FRAME_PADDING - 2.;
            for (label, path) in panes.into_iter().flatten() {
                let image = view.diff_ui.load_image(&path, scale);
                show_image_pane(ui, label, image, pane_width, palette);
            }
        });
}

fn show_image_pane(
    ui: &mut Ui<'_>,
    label: &str,
    image: Option<PreviewImage>,
    max_width: f32,
    palette: &Palette,
) {
    ui.column()
        .items_center()
        .gap(PREVIEW_LABEL_GAP)
        .children(|ui| {
            ui.text(label)
                .text_size(PREVIEW_TEXT_SIZE)
                .font_medium()
                .text_color(theme::rgb(palette.text_muted));
            ui.row()
                .center()
                .p(PREVIEW_FRAME_PADDING)
                .rounded_md()
                .bg(theme::rgb(palette.inset))
                .border(1, theme::rgb(palette.border_muted))
                .children(|ui| match &image {
                    Some(image) => {
                        let (width, height) = fit_image(image.size, max_width);
                        ui.image(&image.bitmap).alt(label).size(width, height);
                    }
                    None => {
                        ui.text("No preview")
                            .text_color(theme::rgb(palette.text_faint));
                    }
                });
            if let Some((width, height)) = image.and_then(|image| image.pixels) {
                ui.text(format_args!("{width}×{height}"))
                    .text_size(PREVIEW_TEXT_SIZE)
                    .text_color(theme::rgb(palette.text_faint));
            }
        });
}

pub(super) fn show_collapse_chevron(ui: &mut Ui<'_>, collapsed: bool) {
    ui.text(if collapsed { "▸" } else { "▾" })
        .text_size(theme::CHEVRON_SIZE)
        .offset(0, -CHEVRON_GLYPH_RAISE);
}

pub(super) fn show_viewed_button(
    ui: &mut Ui<'_>,
    size: ButtonSize,
    viewed: bool,
    label: &str,
) -> Response {
    let palette = theme::get_palette(ui);
    let compact = matches!(size, ButtonSize::Compact);
    let (box_size, check_size) = if compact { (10., 8.) } else { (12., 9.) };
    let box_color = if viewed {
        palette.accent
    } else {
        palette.text_faint
    };
    show_button(ui, size, true, |ui| {
        ui.row()
            .size(box_size, box_size)
            .center()
            .rounded(CHECK_RADIUS)
            .border(1, theme::rgb(box_color))
            .when(viewed, |check| {
                check
                    .bg(theme::rgb(palette.accent))
                    .text_color(theme::rgb(palette.card))
                    .text_size(check_size)
            })
            .children(|ui| {
                if viewed {
                    ui.text("✓");
                }
            });
        ui.text(label);
    })
}

pub(super) fn get_header_top_padding(file: usize) -> f32 {
    if file == 0 {
        FIRST_FILE_HEADER_TOP_PADDING
    } else {
        FILE_HEADER_TOP_PADDING
    }
}

fn fit_image((width, height): (f32, f32), max_width: f32) -> (f32, f32) {
    let scale = 1_f32
        .min(max_width.max(1.) / width.max(1.))
        .min(PREVIEW_HEIGHT / height.max(1.));
    (width * scale, height * scale)
}

fn decode_image(path: &Path, scale: f32) -> Option<PreviewImage> {
    let bytes = std::fs::read(path).ok()?;
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase);
    let decode = match extension.as_deref() {
        Some("svg") => return rasterize_svg(&bytes, scale),
        Some("jpg" | "jpeg") => Bitmap::from_jpeg,
        Some("webp") => Bitmap::from_webp,
        _ => Bitmap::from_png,
    };
    let bitmap = decode(&bytes).ok()?;
    let (width, height) = bitmap.size();
    Some(PreviewImage {
        size: (width as f32, height as f32),
        pixels: Some((width, height)),
        bitmap,
    })
}

fn rasterize_svg(bytes: &[u8], scale: f32) -> Option<PreviewImage> {
    let tree = usvg::Tree::from_data(bytes, &usvg::Options::default()).ok()?;
    let size = tree.size();
    let width = (size.width() * scale).ceil() as u32;
    let height = (size.height() * scale).ceil() as u32;
    let mut pixmap = tiny_skia::Pixmap::new(width, height)?;
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(
            width as f32 / size.width(),
            height as f32 / size.height(),
        ),
        &mut pixmap.as_mut(),
    );
    let rgba: Vec<u8> = pixmap
        .pixels()
        .iter()
        .map(|pixel| pixel.demultiply())
        .flat_map(|pixel| [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()])
        .collect();
    Some(PreviewImage {
        bitmap: Bitmap::from_rgba(width, height, rgba)?,
        size: (size.width(), size.height()),
        pixels: None,
    })
}
