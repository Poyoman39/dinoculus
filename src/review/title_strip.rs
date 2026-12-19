use std::iter::once;
use std::sync::LazyLock;

use cpui::{Align, Bitmap, Container, CursorIcon, Font, FontSystem, FontWeight, Response, Ui};

use crate::review::{ReviewView, attention_sort, named_diffs, tree_card};
use crate::theme;

const APP_NAME: &str = "dinoculus";
const SETTINGS_LABEL: &str = "Settings";
const OVERFLOW_LABEL: &str = "⋯";
const MODE_BRANCH_SEPARATOR: &str = " · ";
const TITLE_FONT_SIZE: f32 = 12.;
const MODE_FONT_SIZE: f32 = 11.;
const APP_NAME_FONT: Font = Font::ui(TITLE_FONT_SIZE).weight(FontWeight::SEMIBOLD);
const MODE_FONT: Font = Font::ui(MODE_FONT_SIZE).weight(FontWeight::SEMIBOLD);
const PILL_FONT: Font = Font::ui(MODE_FONT_SIZE);
const SEGMENT_FONT: Font = Font::ui(TITLE_FONT_SIZE).weight(FontWeight::MEDIUM);
const OUTER_GAP: f32 = 8.;
const INNER_GAP: f32 = 8.;
const OUTER_RIGHT_PADDING: f32 = theme::GAP + 6.;
const MIN_TITLE_WIDTH: f32 = 48.;
const MIN_MODE_WIDTH: f32 = 32.;
const MODE_PILL_PADDING: f32 = 16.;
const PILL_PADDING_AND_BORDER: f32 = 18.;
const TREE_TOGGLE_WIDTH: f32 = 28.;
const SORT_BUTTON_RESERVE: f32 = 32.;
const APP_ICON_WIDTH: f32 = 14.;
const PILL_PADDING_X: f32 = 8.;
const PILL_PADDING_Y: f32 = 2.;
const SEGMENT_HORIZONTAL_PADDING: f32 = 24.;
const SEGMENTED_PADDING: f32 = 4.;
const SEGMENT_SEPARATOR_WIDTH: f32 = 5.;
const OVERFLOW_MENU_MAX_WIDTH: f32 = 520.;

static APP_ICON: LazyLock<Option<Bitmap>> =
    LazyLock::new(|| Bitmap::from_png(include_bytes!("../../assets/icon-32.png")).ok());

#[derive(Default)]
pub(super) struct ChromeUi {
    overflow_pill: Option<Response>,
    overflow_menu_open: bool,
    diff_switch_width: Option<f32>,
}

pub(super) fn show(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let palette = theme::get_palette(ui);
    let inset = ui.title_bar_insets().left;
    let start_left = if inset > 0. { inset } else { theme::GAP };
    let plan = plan_title_strip(
        &measure_title_strip(view, ui, start_left),
        view.tree_visible,
    );
    let mode_label =
        truncate_mode_label_to_width(&view.review.mode.label, plan.mode_text_width(), |text| {
            measure_text(ui.font_system(), MODE_FONT, text)
        });
    view.chrome_ui.overflow_pill = ui
        .row()
        .w_fill()
        .h(get_title_strip_height())
        .gap(OUTER_GAP)
        .pl(plan.leading_inset)
        .pr(OUTER_RIGHT_PADDING)
        .text_size(TITLE_FONT_SIZE)
        .text_color(theme::rgb(palette.text_muted))
        .drag_window()
        .children(|ui| {
            if plan.start_visible {
                show_strip_start(view, ui, &plan, start_left);
            }
            ui.row()
                .w_fill()
                .h_fill()
                .gap(INNER_GAP)
                .overflow_hidden()
                .children(|ui| show_strip_middle(view, ui, &plan, &mode_label));
            let overflow_pill = plan
                .switch_collapsed
                .then(|| show_pill_button(ui, OVERFLOW_LABEL, view.chrome_ui.overflow_menu_open));
            if show_pill_button(ui, SETTINGS_LABEL, false).clicked() {
                view.open_settings_modal();
            }
            overflow_pill
        });
}

fn show_strip_start(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    plan: &TitleStripPlan,
    start_left: f32,
) {
    ui.row()
        .w(plan.start_width)
        .h_fill()
        .pl(start_left)
        .when(plan.show_sort, |start| {
            start.pr(theme::GAP).justify_between()
        })
        .children(|ui| {
            tree_card::show_tree_toggle(view, ui);
            if plan.show_sort {
                attention_sort::show_sort_button(view, ui);
            }
        });
}

fn show_strip_middle(
    view: &mut ReviewView,
    ui: &mut Ui<'_>,
    plan: &TitleStripPlan,
    mode_label: &str,
) {
    let palette = theme::get_palette(ui);
    if plan.show_icon
        && let Some(icon) = APP_ICON.as_ref()
    {
        ui.image(icon).size(APP_ICON_WIDTH, APP_ICON_WIDTH);
    }
    if plan.show_app_name {
        ui.text(APP_NAME)
            .font_semibold()
            .text_color(theme::rgb(palette.text));
    }
    if plan.show_mode {
        show_mode_pill(view, ui, plan.mode_width, mode_label);
    }
    ui.row().max_w(plan.title_width).children(|ui| {
        ui.text(view.review.title.as_str())
            .truncate()
            .text_color(theme::rgb(palette.text));
    });
    if view.diff_names.len() > 1 && !plan.switch_collapsed {
        show_measured_diff_switch(view, ui);
    }
}

fn show_mode_pill(view: &ReviewView, ui: &mut Ui<'_>, width: f32, label: &str) {
    let colors = view.review.mode.get_mode_colors(theme::get_palette(ui));
    let (_, pill) = ui
        .row()
        .max_w(width)
        .overflow_hidden()
        .px(PILL_PADDING_X)
        .py(PILL_PADDING_Y)
        .rounded_full()
        .bg(theme::rgba(colors.tint))
        .text_color(theme::rgb(colors.accent))
        .font_semibold()
        .text_size(MODE_FONT_SIZE)
        .children_with_response(|ui| {
            ui.text(label).truncate();
        });
    ui.tooltip_with(&pill, &view.review.mode.label);
}

fn show_measured_diff_switch(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let (_, switch) = ui
        .row()
        .children_with_response(|ui| named_diffs::show_diff_switch(view, ui));
    let width = switch.rect().w;
    if width > 0. {
        view.chrome_ui.diff_switch_width = Some(width);
    }
}

pub(super) fn show_overflow_menu(view: &mut ReviewView, ui: &mut Ui<'_>) {
    let Some(pill) = view.chrome_ui.overflow_pill else {
        view.chrome_ui.overflow_menu_open = false;
        return;
    };
    let width = (ui.window_size().0 - 2. * OUTER_RIGHT_PADDING).clamp(0., OVERFLOW_MENU_MAX_WIDTH);
    view.chrome_ui.overflow_menu_open = ui
        .popover(&pill)
        .align(Align::End)
        .w(width)
        .children(|ui| {
            ui.scroll()
                .flex_row()
                .w_fill()
                .children(|ui| show_measured_diff_switch(view, ui));
        })
        .is_some();
}

pub(super) fn show_pill(ui: &mut Ui<'_>, content: impl FnOnce(&mut Ui<'_>)) -> Response {
    let (_, response) = build_pill(ui).children_with_response(content);
    response
}

fn show_pill_button(ui: &mut Ui<'_>, label: &str, active: bool) -> Response {
    let accent = theme::rgb(theme::get_palette(ui).accent);
    let (_, response) = build_pill(ui)
        .when(active, |pill| pill.border(1, accent))
        .hover(|style| style.border(1, accent))
        .children_with_response(|ui| {
            ui.text(label);
        });
    if response.hovered() {
        ui.set_cursor(CursorIcon::Pointer);
    }
    response
}

fn build_pill<'u, 'a>(ui: &'u mut Ui<'a>) -> Container<'u, 'a> {
    let palette = theme::get_palette(ui);
    ui.row()
        .px(PILL_PADDING_X)
        .py(PILL_PADDING_Y)
        .rounded_full()
        .bg(theme::rgb(palette.surface))
        .border(1, theme::rgb(palette.border))
        .text_color(theme::rgb(palette.text))
        .text_size(MODE_FONT_SIZE)
}

fn measure_title_strip(view: &ReviewView, ui: &Ui<'_>, start_left: f32) -> TitleStripMetrics {
    let fonts = ui.font_system();
    let start_min_width = start_left + TREE_TOGGLE_WIDTH;
    let diff_count = view.diff_names.len();
    TitleStripMetrics {
        strip_width: ui.window_size().0,
        diff_count,
        diff_switch_width: if diff_count > 1 {
            view.chrome_ui
                .diff_switch_width
                .unwrap_or_else(|| estimate_diff_switch_width(&view.diff_names, fonts))
        } else {
            0.
        },
        start_full_width: if view.tree_visible {
            theme::GAP + view.tree_width
        } else {
            start_min_width
        },
        start_min_width,
        start_sort_min_width: start_left + theme::GAP + TREE_TOGGLE_WIDTH + SORT_BUTTON_RESERVE,
        hidden_start_inset: start_left,
        settings_width: measure_text(fonts, PILL_FONT, SETTINGS_LABEL) + PILL_PADDING_AND_BORDER,
        overflow_width: measure_text(fonts, PILL_FONT, OVERFLOW_LABEL) + PILL_PADDING_AND_BORDER,
        icon_width: APP_ICON_WIDTH,
        app_name_width: measure_text(fonts, APP_NAME_FONT, APP_NAME),
        mode_full_width: measure_text(fonts, MODE_FONT, &view.review.mode.label)
            + MODE_PILL_PADDING,
    }
}

fn estimate_diff_switch_width(names: &[Option<String>], fonts: &FontSystem) -> f32 {
    let segments = names
        .iter()
        .map(|name| {
            measure_text(fonts, SEGMENT_FONT, name.as_deref().unwrap_or_default())
                + SEGMENT_HORIZONTAL_PADDING
        })
        .sum::<f32>();
    SEGMENTED_PADDING + segments + names.len().saturating_sub(1) as f32 * SEGMENT_SEPARATOR_WIDTH
}

fn measure_text(fonts: &FontSystem, font: Font, text: &str) -> f32 {
    fonts.measure(font, text).ceil()
}

pub(super) fn get_title_strip_height() -> f32 {
    theme::TITLEBAR_HEIGHT
}

#[derive(Debug, Clone, Copy)]
struct TitleStripMetrics {
    strip_width: f32,
    diff_count: usize,
    diff_switch_width: f32,
    start_full_width: f32,
    start_min_width: f32,
    start_sort_min_width: f32,
    hidden_start_inset: f32,
    settings_width: f32,
    overflow_width: f32,
    icon_width: f32,
    app_name_width: f32,
    mode_full_width: f32,
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct TitleStripPlan {
    strip_width: f32,
    start_visible: bool,
    start_width: f32,
    leading_inset: f32,
    show_sort: bool,
    switch_collapsed: bool,
    show_icon: bool,
    show_app_name: bool,
    show_mode: bool,
    mode_width: f32,
    title_width: f32,
}

impl TitleStripPlan {
    fn mode_text_width(&self) -> f32 {
        if self.show_mode {
            (self.mode_width - MODE_PILL_PADDING).max(0.)
        } else {
            0.
        }
    }
}

/// Fits optional controls around a stable title share, hiding them by priority.
fn plan_title_strip(metrics: &TitleStripMetrics, tree_visible: bool) -> TitleStripPlan {
    let title_target = title_target_width(metrics, tree_visible);
    let mut plan = TitleStripPlan {
        strip_width: metrics.strip_width,
        start_visible: true,
        start_width: desired_start_width(metrics, tree_visible),
        show_icon: true,
        show_app_name: true,
        show_mode: true,
        mode_width: metrics.mode_full_width,
        ..TitleStripPlan::default()
    };
    plan.switch_collapsed = metrics.diff_count > 1
        && middle_minimum_width(metrics, &plan, true, true, true, title_target)
            > available_middle_width(metrics, &plan);

    plan.start_width = metrics.start_min_width;
    plan.show_sort = false;
    if available_middle_width(metrics, &plan) < title_target {
        plan.start_visible = false;
        plan.start_width = 0.;
        plan.leading_inset = metrics.hidden_start_inset;
    } else if tree_visible {
        plan.start_width = metrics.start_sort_min_width;
        if available_middle_width(metrics, &plan) >= title_target {
            plan.show_sort = true;
            let surplus = available_middle_width(metrics, &plan) - title_target;
            plan.start_width = (metrics.start_sort_min_width + surplus)
                .min(desired_start_width(metrics, tree_visible));
        } else {
            plan.start_width = metrics.start_min_width;
        }
    }

    loop {
        if middle_minimum_width(
            metrics,
            &plan,
            plan.show_icon,
            plan.show_app_name,
            plan.show_mode,
            title_target,
        ) <= available_middle_width(metrics, &plan)
        {
            break;
        }
        if plan.show_app_name {
            plan.show_app_name = false;
        } else if plan.show_icon {
            plan.show_icon = false;
        } else if plan.show_mode {
            plan.show_mode = false;
            plan.mode_width = 0.;
        } else {
            break;
        }
    }

    let mut fixed_width = 0.;
    let mut child_count = 1;
    if plan.show_icon {
        fixed_width += metrics.icon_width;
        child_count += 1;
    }
    if plan.show_app_name {
        fixed_width += metrics.app_name_width;
        child_count += 1;
    }
    if plan.show_mode {
        child_count += 1;
    }
    if metrics.diff_count > 1 && !plan.switch_collapsed {
        fixed_width += metrics.diff_switch_width;
        child_count += 1;
    }
    let remaining = (available_middle_width(metrics, &plan)
        - fixed_width
        - (child_count - 1) as f32 * INNER_GAP)
        .max(0.);
    if plan.show_mode {
        plan.mode_width = metrics
            .mode_full_width
            .min((remaining - title_target).max(0.));
    }
    plan.title_width = (remaining - plan.mode_width).max(0.).min(title_target);
    plan
}

fn desired_start_width(metrics: &TitleStripMetrics, tree_visible: bool) -> f32 {
    if tree_visible {
        metrics.start_full_width.max(metrics.start_sort_min_width)
    } else {
        metrics.start_min_width
    }
}

fn title_target_width(metrics: &TitleStripMetrics, tree_visible: bool) -> f32 {
    let expanded = full_non_title_width(metrics, false, tree_visible);
    let collapsed = full_non_title_width(metrics, true, tree_visible);
    let reserved = if metrics.diff_count > 1 {
        expanded.max(collapsed)
    } else {
        expanded
    };
    (metrics.strip_width - reserved).max(MIN_TITLE_WIDTH)
}

fn full_non_title_width(metrics: &TitleStripMetrics, collapsed: bool, tree_visible: bool) -> f32 {
    let collapsed = collapsed && metrics.diff_count > 1;
    let outer_child_count = if collapsed { 4 } else { 3 };
    let middle_child_count = if !collapsed && metrics.diff_count > 1 {
        5
    } else {
        4
    };
    let mut width = metrics.settings_width
        + OUTER_RIGHT_PADDING
        + desired_start_width(metrics, tree_visible)
        + (outer_child_count - 1) as f32 * OUTER_GAP
        + metrics.icon_width
        + metrics.app_name_width
        + metrics.mode_full_width
        + (middle_child_count - 1) as f32 * INNER_GAP;
    if collapsed {
        width += metrics.overflow_width;
    } else if metrics.diff_count > 1 {
        width += metrics.diff_switch_width;
    }
    width
}

fn available_middle_width(metrics: &TitleStripMetrics, plan: &TitleStripPlan) -> f32 {
    let mut fixed_width = metrics.settings_width + OUTER_RIGHT_PADDING + plan.leading_inset;
    let mut child_count = 2;
    if plan.start_visible {
        fixed_width += plan.start_width;
        child_count += 1;
    }
    if plan.switch_collapsed {
        fixed_width += metrics.overflow_width;
        child_count += 1;
    }
    (metrics.strip_width - fixed_width - (child_count - 1) as f32 * OUTER_GAP).max(0.)
}

fn middle_minimum_width(
    metrics: &TitleStripMetrics,
    plan: &TitleStripPlan,
    show_icon: bool,
    show_app_name: bool,
    show_mode: bool,
    title_width: f32,
) -> f32 {
    let mut width = title_width;
    let mut child_count = 1;
    if show_icon {
        width += metrics.icon_width;
        child_count += 1;
    }
    if show_app_name {
        width += metrics.app_name_width;
        child_count += 1;
    }
    if show_mode {
        width += MIN_MODE_WIDTH;
        child_count += 1;
    }
    if metrics.diff_count > 1 && !plan.switch_collapsed {
        width += metrics.diff_switch_width;
        child_count += 1;
    }
    width + (child_count - 1) as f32 * INNER_GAP
}

fn truncate_mode_label_to_width(
    label: &str,
    max_width: f32,
    measure: impl Fn(&str) -> f32,
) -> String {
    if max_width <= 0. {
        return String::new();
    }
    if measure(label) <= max_width {
        return label.to_string();
    }
    let max_budget = label.rsplit_once(MODE_BRANCH_SEPARATOR).map_or_else(
        || label.chars().count(),
        |(_, branch)| branch.chars().count(),
    );
    let mut low = 1;
    let mut high = max_budget;
    let mut best = String::new();
    while low <= high {
        let budget = (low + high) / 2;
        let candidate = truncate_mode_label(label, budget);
        if measure(&candidate) <= max_width {
            best = candidate;
            low = budget + 1;
        } else {
            high = budget - 1;
        }
    }
    best
}

fn truncate_middle(text: &str, budget: usize) -> String {
    let length = text.chars().count();
    if length <= budget {
        text.to_string()
    } else {
        let tail_length = (budget - 1) / 2;
        text.chars()
            .take(budget - 1 - tail_length)
            .chain(once('…'))
            .chain(text.chars().skip(length - tail_length))
            .collect()
    }
}

fn truncate_mode_label(label: &str, budget: usize) -> String {
    label.rsplit_once(MODE_BRANCH_SEPARATOR).map_or_else(
        || truncate_middle(label, budget),
        |(mode, branch)| {
            format!(
                "{mode}{MODE_BRANCH_SEPARATOR}{}",
                truncate_middle(branch, budget)
            )
        },
    )
}

pub(super) fn format_window_title(title: &str) -> String {
    format!("dinoculus — {title}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn metrics(strip_width: f32, diff_switch_width: f32, diff_count: usize) -> TitleStripMetrics {
        TitleStripMetrics {
            strip_width,
            diff_count,
            diff_switch_width,
            start_full_width: 308.,
            start_min_width: 36.,
            start_sort_min_width: 76.,
            hidden_start_inset: 0.,
            settings_width: 80.,
            overflow_width: 30.,
            icon_width: 14.,
            app_name_width: 60.,
            mode_full_width: 150.,
        }
    }

    fn assert_outer_content_fits(metrics: &TitleStripMetrics, plan: &TitleStripPlan) {
        let mut fixed_width = metrics.settings_width + OUTER_RIGHT_PADDING + plan.leading_inset;
        let mut child_count = 2;
        if plan.start_visible {
            fixed_width += plan.start_width;
            child_count += 1;
        }
        if plan.switch_collapsed {
            fixed_width += metrics.overflow_width;
            child_count += 1;
        }
        assert!(fixed_width + (child_count - 1) as f32 * OUTER_GAP <= metrics.strip_width + 0.001);
        let available_title = available_middle_width(metrics, plan);
        if available_title >= MIN_TITLE_WIDTH {
            assert!(plan.title_width + 0.001 >= MIN_TITLE_WIDTH);
        } else {
            assert_eq!(plan.title_width, available_title);
        }
        assert!(plan.title_width >= 0.);
        assert!(plan.mode_width >= 0.);
    }

    #[test]
    fn wide_layout_keeps_multiple_diffs_expanded() {
        let metrics = metrics(1200., 300., 3);
        let plan = plan_title_strip(&metrics, true);
        assert!(!plan.switch_collapsed);
        assert!(plan.start_visible && plan.show_sort);
        assert!(plan.show_icon && plan.show_app_name && plan.show_mode);
        assert_eq!(plan.mode_width, 150.);
        assert!(plan.title_width > 0.);
        assert_outer_content_fits(&metrics, &plan);
    }

    #[test]
    fn narrow_layout_collapses_diffs_and_truncates_secondary_content() {
        let metrics = metrics(600., 300., 3);
        let plan = plan_title_strip(&metrics, true);
        assert!(plan.switch_collapsed);
        assert!(!plan.show_app_name);
        assert!(plan.show_icon && plan.show_mode);
        assert_eq!(plan.mode_width, 66.);
        assert_eq!(plan.title_width, 48.);
        assert_outer_content_fits(&metrics, &plan);
    }

    #[test]
    fn narrow_layout_hides_start_to_preserve_minimum_title() {
        let metrics = metrics(220., 300., 4);
        let plan = plan_title_strip(&metrics, true);
        assert!(plan.switch_collapsed);
        assert!(!plan.start_visible);
        assert!(!plan.show_icon && !plan.show_app_name && !plan.show_mode);
        assert_eq!(plan.title_width, MIN_TITLE_WIDTH);
        assert_outer_content_fits(&metrics, &plan);
    }

    #[test]
    fn hidden_start_keeps_traffic_lights_inset() {
        let traffic_lights_inset = 79.;
        let metrics = TitleStripMetrics {
            start_min_width: 107.,
            start_sort_min_width: 147.,
            hidden_start_inset: traffic_lights_inset,
            ..metrics(220., 300., 4)
        };
        let plan = plan_title_strip(&metrics, true);
        assert!(!plan.start_visible);
        assert_eq!(plan.leading_inset, traffic_lights_inset);
        assert_outer_content_fits(&metrics, &plan);
    }

    #[test]
    fn start_threshold_preserves_title_at_193_and_194() {
        let at_193 = plan_title_strip(&metrics(193., 300., 3), true);
        let at_194 = plan_title_strip(&metrics(194., 300., 3), true);
        assert!(!at_193.start_visible);
        assert!(!at_194.start_visible);
        assert_eq!(at_193.title_width, MIN_TITLE_WIDTH);
        assert_eq!(at_194.title_width, MIN_TITLE_WIDTH);

        let before = plan_title_strip(&metrics(231., 300., 3), true);
        let at = plan_title_strip(&metrics(232., 300., 3), true);
        let after = plan_title_strip(&metrics(233., 300., 3), true);
        assert!(!before.start_visible);
        assert!(at.start_visible && after.start_visible);
        assert_eq!(before.title_width, MIN_TITLE_WIDTH);
        assert_eq!(at.title_width, MIN_TITLE_WIDTH);
        assert_eq!(after.title_width, MIN_TITLE_WIDTH);
    }

    #[test]
    fn title_width_is_monotonic_across_narrow_and_representation_thresholds() {
        let at_903 = plan_title_strip(&metrics(903., 300., 3), true);
        let at_904 = plan_title_strip(&metrics(904., 300., 3), true);
        let at_905 = plan_title_strip(&metrics(905., 300., 3), true);
        assert!(at_903.switch_collapsed);
        assert!(!at_904.switch_collapsed);
        assert!(!at_905.switch_collapsed);
        assert!(at_904.title_width + 0.001 >= at_903.title_width);
        assert!(at_905.title_width + 0.001 >= at_904.title_width);

        let mut previous: Option<(f32, f32)> = None;
        for width in [
            150., 193., 194., 220., 231., 232., 233., 260., 300., 400., 600., 800., 903., 904.,
            905., 1200.,
        ] {
            let metrics = metrics(width, 300., 3);
            let plan = plan_title_strip(&metrics, true);
            let available_title = available_middle_width(&metrics, &plan);
            if available_title >= MIN_TITLE_WIDTH {
                assert!(plan.title_width + 0.001 >= MIN_TITLE_WIDTH);
            } else {
                assert_eq!(plan.title_width, available_title);
            }
            if let Some((previous_width, previous_title)) = previous {
                assert!(
                    plan.title_width + 0.001 >= previous_title,
                    "title shrank from {previous_title} at {previous_width} to {} at {width}",
                    plan.title_width
                );
            }
            assert_outer_content_fits(&metrics, &plan);
            previous = Some((width, plan.title_width));
        }
    }

    #[test]
    fn measured_diff_width_not_viewport_alone_controls_collapsing() {
        let narrow_switch = metrics(800., 100., 2);
        let wide_switch = metrics(800., 500., 2);
        assert!(!plan_title_strip(&narrow_switch, true).switch_collapsed);
        assert!(plan_title_strip(&wide_switch, true).switch_collapsed);
    }
}
