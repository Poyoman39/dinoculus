use std::iter::once;
use std::sync::{Arc, LazyLock};

use gpui::{
    AnyElement, AnyView, App, Div, FontWeight, Image, ImageFormat, Pixels, SharedString, Stateful,
    Window, div, img, prelude::*, px, rgb, rgba,
};
use gpui_component::tooltip::Tooltip;
use gpui_component::{TITLE_BAR_HEIGHT, TitleBar, window_paddings};

use crate::review::ReviewView;
use crate::review::tree_card::render_tree_toggle;
use crate::theme::{self, Palette};
use crate::window_chrome;

const MODE_BRANCH_SEPARATOR: &str = " · ";
const TITLE_FONT_SIZE: Pixels = px(12.);
const MODE_FONT_SIZE: Pixels = px(11.);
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
const STOCK_TITLE_BAR_LEFT_PADDING: f32 = 12.;
const FULLSCREEN_TITLE_BAR_INSET: f32 = 12.;
const SEGMENT_HORIZONTAL_PADDING: f32 = 24.;
const SEGMENTED_PADDING: f32 = 4.;
const SEGMENT_SEPARATOR_WIDTH: f32 = 5.;
const OVERFLOW_MENU_MAX_WIDTH: f32 = 520.;

static APP_ICON: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../assets/icon-32.png").to_vec(),
    ))
});

impl ReviewView {
    pub(super) fn render_title_strip(
        &self,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if window_chrome::is_client_decorated(window) {
            let left = window_chrome::render_window_controls(
                window,
                cx,
                palette,
                window_chrome::WindowControlSide::Left,
            );
            let right = window_chrome::render_window_controls(
                window,
                cx,
                palette,
                window_chrome::WindowControlSide::Right,
            );
            TitleBar::new()
                .window_controls(false)
                .h(window_chrome::CUSTOM_TITLE_BAR_HEIGHT)
                .children(left)
                .child(self.render_title_strip_content(palette, window, cx))
                .children(right)
                .into_any_element()
        } else {
            self.render_title_strip_content(palette, window, cx)
                .into_any_element()
        }
    }

    fn render_title_strip_content(
        &self,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let colors = self.review.mode.get_mode_colors(palette);
        let layout = self.title_strip_layout(window, cx);
        let mode_label =
            truncate_mode_label_to_width(&self.review.mode.label, layout.mode_text_width(), window);
        let client_decorated = window_chrome::is_client_decorated(window);
        div()
            .id("title-strip")
            .when(client_decorated, |strip| strip.flex_1().min_w_0())
            .when(!client_decorated, |strip| strip.flex_none())
            .h(if client_decorated {
                window_chrome::CUSTOM_TITLE_BAR_HEIGHT
            } else if cfg!(target_os = "linux") {
                TITLE_BAR_HEIGHT
            } else {
                px(theme::TITLEBAR_HEIGHT)
            })
            .flex()
            .items_center()
            .gap_2()
            .pl(px(layout.leading_inset))
            .pr(px(OUTER_RIGHT_PADDING))
            .text_size(TITLE_FONT_SIZE)
            .text_color(rgb(palette.text_muted))
            .when(!cfg!(target_os = "linux"), |strip| {
                strip.on_click(|event, window, _| {
                    if event.click_count() == 2 {
                        window.titlebar_double_click();
                    }
                })
            })
            .when(layout.start_visible, |strip| {
                strip.child(self.render_title_strip_start(
                    palette,
                    cx,
                    layout.start_width,
                    layout.show_sort,
                ))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap_2()
                    .when(layout.show_icon, |strip| {
                        strip.child(img(APP_ICON.clone()).size(px(APP_ICON_WIDTH)).flex_none())
                    })
                    .when(layout.show_app_name, |strip| {
                        strip.child(
                            div()
                                .flex_none()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(palette.text))
                                .child("dinoculus"),
                        )
                    })
                    .when(layout.show_mode, |strip| {
                        strip.child(
                            div()
                                .id("mode-pill")
                                .flex_none()
                                .max_w(px(layout.mode_width))
                                .overflow_hidden()
                                .px_2()
                                .py_0p5()
                                .rounded_full()
                                .bg(rgba(colors.tint))
                                .text_color(rgb(colors.accent))
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_size(MODE_FONT_SIZE)
                                .tooltip(build_text_tooltip(self.review.mode.label.clone()))
                                .child(mode_label),
                        )
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .max_w(px(layout.title_width))
                            .truncate()
                            .text_color(rgb(palette.text))
                            .child(self.review.title.clone()),
                    )
                    .when(
                        self.diff_names.len() > 1 && !layout.switch_collapsed,
                        |strip| strip.child(self.render_diff_switch(palette, cx)),
                    ),
            )
            .when(layout.switch_collapsed, |strip| {
                strip.child(self.render_overflow_pill(palette, cx))
            })
            .child(render_settings_pill(palette, cx))
    }

    fn render_title_strip_start(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
        start_width: f32,
        show_sort: bool,
    ) -> Div {
        div()
            .flex_none()
            .w(px(start_width))
            .h_full()
            .flex()
            .items_center()
            .pl(px(if cfg!(target_os = "linux") {
                theme::GAP
            } else {
                theme::TRAFFIC_LIGHTS_WIDTH
            }))
            .when(show_sort, |start| {
                start.pr(px(theme::GAP)).justify_between()
            })
            .child(render_tree_toggle(self.tree_visible, palette, cx))
            .when(show_sort, |start| {
                start.child(self.render_sort_button(palette, cx))
            })
    }

    fn title_strip_layout(&self, window: &Window, cx: &Context<Self>) -> TitleStripPlan {
        let metrics = self.measure_title_strip(window, cx);
        plan_title_strip(&metrics, self.tree_visible)
    }

    fn measure_title_strip(&self, window: &Window, cx: &Context<Self>) -> TitleStripMetrics {
        let paddings = window_paddings(window);
        let client_decorated = window_chrome::is_client_decorated(window);
        let stock_padding = if client_decorated {
            STOCK_TITLE_BAR_LEFT_PADDING
                + if window.is_fullscreen() {
                    FULLSCREEN_TITLE_BAR_INSET
                } else {
                    0.
                }
        } else {
            0.
        };
        let strip_width = (f32::from(window.viewport_size().width)
            - f32::from(paddings.left)
            - f32::from(paddings.right)
            - window_chrome::window_controls_width(window, cx)
            - stock_padding)
            .max(0.);
        let (start_left, hidden_start_inset) = if cfg!(target_os = "linux") {
            (theme::GAP, 0.)
        } else {
            (theme::TRAFFIC_LIGHTS_WIDTH, theme::TRAFFIC_LIGHTS_WIDTH)
        };
        let start_min_width = start_left + TREE_TOGGLE_WIDTH;
        let start_full_width = if self.tree_visible {
            theme::GAP + self.tree_width
        } else {
            start_min_width
        };
        let diff_switch_width = if self.diff_names.len() > 1 {
            let segments = self
                .diff_names
                .iter()
                .map(|name| {
                    text_width(
                        name.as_deref().unwrap_or_default(),
                        TITLE_FONT_SIZE,
                        FontWeight::MEDIUM,
                        window,
                    ) + SEGMENT_HORIZONTAL_PADDING
                })
                .sum::<f32>();
            SEGMENTED_PADDING
                + segments
                + (self.diff_names.len() - 1) as f32 * SEGMENT_SEPARATOR_WIDTH
        } else {
            0.
        };
        TitleStripMetrics {
            strip_width,
            diff_count: self.diff_names.len(),
            diff_switch_width,
            start_full_width,
            start_min_width,
            start_sort_min_width: start_left + theme::GAP + TREE_TOGGLE_WIDTH + SORT_BUTTON_RESERVE,
            hidden_start_inset,
            settings_width: pill_width("Settings", MODE_FONT_SIZE, FontWeight::NORMAL, window),
            overflow_width: pill_width("⋯", MODE_FONT_SIZE, FontWeight::NORMAL, window),
            icon_width: APP_ICON_WIDTH,
            app_name_width: text_width("dinoculus", TITLE_FONT_SIZE, FontWeight::SEMIBOLD, window),
            mode_full_width: text_width(
                &self.review.mode.label,
                MODE_FONT_SIZE,
                FontWeight::SEMIBOLD,
                window,
            ) + MODE_PILL_PADDING,
        }
    }

    fn render_overflow_pill(&self, palette: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        window_chrome::prevent_titlebar_drag(render_pill(palette))
            .id("overflow-pill")
            .cursor_pointer()
            .when(self.overflow_menu_open, |pill| {
                pill.border_color(rgb(palette.accent))
            })
            .hover(|style| style.border_color(rgb(palette.accent)))
            .on_click(cx.listener(|view, _, _, cx| view.toggle_overflow_menu(cx)))
            .child("⋯")
    }

    fn toggle_overflow_menu(&mut self, cx: &mut Context<Self>) {
        self.overflow_menu_open = !self.overflow_menu_open;
        cx.notify();
    }

    fn close_overflow_menu(&mut self, cx: &mut Context<Self>) {
        self.overflow_menu_open = false;
        cx.notify();
    }

    pub(super) fn render_overflow_menu(
        &self,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !self.overflow_menu_open {
            return None;
        }
        let layout = self.title_strip_layout(window, cx);
        layout.switch_collapsed.then(|| {
            let menu_width = (layout.strip_width - 2. * OUTER_RIGHT_PADDING).max(0.);
            div()
                .id("overflow-menu")
                .absolute()
                .inset_0()
                .occlude()
                .on_click(cx.listener(|view, _, _, cx| view.close_overflow_menu(cx)))
                .child(
                    div()
                        .id("overflow-menu-card")
                        .occlude()
                        .absolute()
                        .top(px(if window_chrome::is_client_decorated(window) {
                            f32::from(window_chrome::CUSTOM_TITLE_BAR_HEIGHT) - 4.
                        } else {
                            theme::TITLEBAR_HEIGHT - 4.
                        }))
                        .right(px(OUTER_RIGHT_PADDING))
                        .w(px(menu_width))
                        .max_w(px(OVERFLOW_MENU_MAX_WIDTH))
                        .p_2()
                        .rounded(px(theme::CARD_RADIUS))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                        .child(
                            div()
                                .id("overflow-menu-scroll")
                                .overflow_x_scroll()
                                .child(self.render_diff_switch(palette, cx)),
                        ),
                )
                .into_any_element()
        })
    }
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

fn plan_title_strip(metrics: &TitleStripMetrics, tree_visible: bool) -> TitleStripPlan {
    // Reserve a stable title share before placing any optional control. The
    // share covers the more demanding of the expanded and collapsed layouts,
    // so appearing controls and changing diff representation cannot take width
    // back from the title.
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

    // Reconsider the start only after the overflow representation is known.
    // The toggle comes first; sort and then the full tree-width alignment may
    // consume surplus, but never the reserved title share.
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

    // Hide lower-priority secondary content progressively, still reserving
    // the same title share at every step.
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

fn render_settings_pill(palette: &Palette, cx: &mut Context<ReviewView>) -> Stateful<Div> {
    window_chrome::prevent_titlebar_drag(render_pill(palette))
        .id("settings")
        .cursor_pointer()
        .hover(|style| style.border_color(rgb(palette.accent)))
        .on_click(cx.listener(|view, _, window, cx| view.open_settings_modal(window, cx)))
        .child("Settings")
}

fn text_width(text: &str, font_size: Pixels, font_weight: FontWeight, window: &Window) -> f32 {
    let mut style = window.text_style();
    style.font_size = font_size.into();
    style.font_weight = font_weight;
    f32::from(
        window
            .text_system()
            .layout_line(text, font_size, &[style.to_run(text.len())], None)
            .width,
    )
}

fn pill_width(text: &str, font_size: Pixels, font_weight: FontWeight, window: &Window) -> f32 {
    text_width(text, font_size, font_weight, window) + PILL_PADDING_AND_BORDER
}

fn truncate_mode_label_to_width(label: &str, max_width: f32, window: &Window) -> String {
    if max_width <= 0. {
        return String::new();
    }
    if text_width(label, MODE_FONT_SIZE, FontWeight::SEMIBOLD, window) <= max_width {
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
        if text_width(&candidate, MODE_FONT_SIZE, FontWeight::SEMIBOLD, window) <= max_width {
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

fn build_text_tooltip(
    text: impl Into<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    let text = text.into();
    move |window, cx| Tooltip::new(text.clone()).build(window, cx)
}

pub(super) fn format_window_title(title: &str) -> String {
    format!("dinoculus — {title}")
}

pub fn render_pill(palette: &Palette) -> gpui::Div {
    div()
        .flex_none()
        .px_2()
        .py_0p5()
        .rounded_full()
        .bg(rgb(palette.surface))
        .border_1()
        .border_color(rgb(palette.border))
        .text_color(rgb(palette.text))
        .text_size(px(11.))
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
        let metrics = TitleStripMetrics {
            start_min_width: 107.,
            start_sort_min_width: 147.,
            hidden_start_inset: theme::TRAFFIC_LIGHTS_WIDTH,
            ..metrics(220., 300., 4)
        };
        let plan = plan_title_strip(&metrics, true);
        assert!(!plan.start_visible);
        assert_eq!(plan.leading_inset, theme::TRAFFIC_LIGHTS_WIDTH);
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
