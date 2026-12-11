use std::sync::{Arc, LazyLock};

use gpui::{FontWeight, Image, ImageFormat, div, img, prelude::*, px, rgb, rgba};

use crate::review::ReviewView;
use crate::review::tree_card::{render_diff_stat, render_tree_toggle};
use crate::settings::get_settings;
use crate::theme::{self, Palette};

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
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let file_count = self.review.files.len();
        let files_label = if file_count == 1 { "file" } else { "files" };
        let folder = self.review.folder;
        let changed_label = if folder { "" } else { " changed" };
        let colors = self.review.mode.get_mode_colors(palette);
        div()
            .id("title-strip")
            .flex_none()
            .h(px(theme::TITLEBAR_HEIGHT))
            .flex()
            .items_center()
            .gap_2()
            .pl(px(theme::TRAFFIC_LIGHTS_WIDTH))
            .pr(px(theme::GAP + 6.))
            .text_size(px(12.))
            .text_color(rgb(palette.text_muted))
            .on_click(|event, window, _| {
                if event.click_count() == 2 {
                    window.titlebar_double_click();
                }
            })
            .child(render_tree_toggle(self.tree_visible, palette, cx))
            .child(img(APP_ICON.clone()).size(px(14.)).flex_none())
            .child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(palette.text))
                    .child("dinoculus"),
            )
            .child(
                div()
                    .flex_none()
                    .px_2()
                    .py_0p5()
                    .rounded_full()
                    .bg(rgba(colors.tint))
                    .text_color(rgb(colors.accent))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(11.))
                    .child(self.review.mode.label.clone()),
            )
            .child(
                div()
                    .min_w_0()
                    .flex_shrink()
                    .truncate()
                    .text_color(rgb(palette.text))
                    .child(self.review.title.clone()),
            )
            .when_some(self.review.link.as_ref(), |strip, link| {
                let url = link.url.clone();
                strip.child(
                    render_pill(palette)
                        .id("link")
                        .text_color(rgb(palette.accent))
                        .cursor_pointer()
                        .hover(Styled::underline)
                        .on_click(move |_, _, cx| cx.open_url(&url))
                        .child(link.label.clone()),
                )
            })
            .when(self.diff_names.len() > 1, |strip| {
                strip.child(self.render_diff_switch(palette, cx))
            })
            .when(!folder, |strip| {
                strip
                    .child(
                        render_pill(palette)
                            .font_family(theme::MONO_FONT)
                            .child(self.review.refs.head.clone()),
                    )
                    .child(
                        div()
                            .flex_none()
                            .text_color(rgb(palette.text_faint))
                            .child("vs"),
                    )
                    .child(
                        render_pill(palette)
                            .font_family(theme::MONO_FONT)
                            .child(self.review.refs.base.clone()),
                    )
            })
            .child(div().flex_1())
            .when(
                get_settings().attention_command.is_some() && !folder,
                |strip| strip.child(self.render_attention_pill(palette, cx)),
            )
            .child(format!("{file_count} {files_label}{changed_label}"))
            .child(
                div()
                    .text_color(rgb(palette.text_faint))
                    .child(format!("{} / {file_count} viewed", self.viewed_files.len())),
            )
            .when(!folder, |strip| {
                let added = self.review.files.iter().map(|file| file.added).sum();
                let removed = self.review.files.iter().map(|file| file.removed).sum();
                strip.children(render_diff_stat(added, removed, palette))
            })
            .child(
                render_pill(palette)
                    .id("settings")
                    .cursor_pointer()
                    .hover(|style| style.border_color(rgb(palette.accent)))
                    .on_click(
                        cx.listener(|view, _, window, cx| view.open_settings_modal(window, cx)),
                    )
                    .child("Settings"),
            )
    }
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
