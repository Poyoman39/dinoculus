use std::iter::once;
use std::sync::{Arc, LazyLock};

use gpui::{
    AnyElement, AnyView, App, Div, FontWeight, Image, ImageFormat, SharedString, Stateful, Window,
    div, img, prelude::*, px, rgb, rgba,
};
use gpui_component::tooltip::Tooltip;

use crate::review::ReviewView;
use crate::review::tree_card::render_tree_toggle;
use crate::theme::{self, Palette};

const DIFF_SWITCH_MIN_WIDTH: f32 = 950.;
const BRANCH_BUDGET_MIN_WIDTHS: [f32; 3] = [1100., 800., 650.];
const BRANCH_BUDGETS: [usize; 4] = [32, 24, 16, 10];
const MODE_BRANCH_SEPARATOR: &str = " · ";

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
    ) -> impl IntoElement {
        let colors = self.review.mode.get_mode_colors(palette);
        let mode_label = &self.review.mode.label;
        let branch_budget = get_branch_budget(f32::from(window.viewport_size().width));
        let switch_collapsed = self.has_collapsed_diff_switch(window);
        div()
            .id("title-strip")
            .flex_none()
            .h(px(theme::TITLEBAR_HEIGHT))
            .flex()
            .items_center()
            .gap_2()
            .pr(px(theme::GAP + 6.))
            .text_size(px(12.))
            .text_color(rgb(palette.text_muted))
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
            .child(self.render_title_strip_start(palette, cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_hidden()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(img(APP_ICON.clone()).size(px(14.)).flex_none())
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(palette.text))
                            .child("dinoculus"),
                    )
                    .child(
                        div()
                            .id("mode-pill")
                            .flex_none()
                            .px_2()
                            .py_0p5()
                            .rounded_full()
                            .bg(rgba(colors.tint))
                            .text_color(rgb(colors.accent))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_size(px(11.))
                            .tooltip(build_text_tooltip(mode_label.clone()))
                            .child(truncate_mode_label(mode_label, branch_budget)),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex_shrink()
                            .truncate()
                            .text_color(rgb(palette.text))
                            .child(self.review.title.clone()),
                    )
                    .when(self.diff_names.len() > 1 && !switch_collapsed, |strip| {
                        strip.child(self.render_diff_switch(palette, cx))
                    }),
            )
            .when(switch_collapsed, |strip| {
                strip.child(self.render_overflow_pill(palette, cx))
            })
            .child(render_settings_pill(palette, cx))
    }

    fn render_title_strip_start(&self, palette: &Palette, cx: &mut Context<Self>) -> Div {
        div()
            .flex_none()
            .h_full()
            .flex()
            .items_center()
            .pl(px(theme::TRAFFIC_LIGHTS_WIDTH))
            .child(render_tree_toggle(self.tree_visible, palette, cx))
            .when(self.tree_visible, |start| {
                start
                    .w(px(theme::GAP + self.tree_width))
                    .justify_between()
                    .pr(px(theme::GAP))
                    .child(self.render_sort_button(palette, cx))
            })
    }

    fn has_collapsed_diff_switch(&self, window: &Window) -> bool {
        self.diff_names.len() > 1 && f32::from(window.viewport_size().width) < DIFF_SWITCH_MIN_WIDTH
    }

    fn toggle_overflow_menu(&mut self, cx: &mut Context<Self>) {
        self.overflow_menu_open = !self.overflow_menu_open;
        cx.notify();
    }

    fn close_overflow_menu(&mut self, cx: &mut Context<Self>) {
        self.overflow_menu_open = false;
        cx.notify();
    }

    fn render_overflow_pill(&self, palette: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        render_pill(palette)
            .id("overflow-pill")
            .cursor_pointer()
            .when(self.overflow_menu_open, |pill| {
                pill.border_color(rgb(palette.accent))
            })
            .hover(|style| style.border_color(rgb(palette.accent)))
            .on_click(cx.listener(|view, _, _, cx| view.toggle_overflow_menu(cx)))
            .child("⋯")
    }

    pub(super) fn render_overflow_menu(
        &self,
        palette: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        (self.overflow_menu_open && self.has_collapsed_diff_switch(window)).then(|| {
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
                        .top(px(theme::TITLEBAR_HEIGHT - 4.))
                        .right(px(theme::GAP + 6.))
                        .p_2()
                        .rounded(px(theme::CARD_RADIUS))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                        .child(self.render_diff_switch(palette, cx)),
                )
                .into_any_element()
        })
    }
}

fn render_settings_pill(palette: &Palette, cx: &mut Context<ReviewView>) -> Stateful<Div> {
    render_pill(palette)
        .id("settings")
        .cursor_pointer()
        .hover(|style| style.border_color(rgb(palette.accent)))
        .on_click(cx.listener(|view, _, window, cx| view.open_settings_modal(window, cx)))
        .child("Settings")
}

fn get_branch_budget(width: f32) -> usize {
    BRANCH_BUDGETS[BRANCH_BUDGET_MIN_WIDTHS
        .iter()
        .filter(|min_width| width < **min_width)
        .count()]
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
