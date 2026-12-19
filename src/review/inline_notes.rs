use gpui::{
    Animation, AnimationExt, AnyElement, Div, ElementId, FontWeight, MouseButton, Stateful, bounce,
    div, ease_in_out, prelude::*, px, rgb, rgba, transparent_black,
};

use crate::badge::{DECORATIONS, LABELS, render_badge_chip, render_comment_body};
use crate::button::{ButtonSize, render_button, render_divider};
use crate::diff::LineRef;
use crate::review::panel::{PanelItem, render_comment_actions};
use crate::review::review_keys::SuggestChange;
use crate::review::threads::PlacedThread;
use crate::review::{PULSE_DURATION, ReviewView};
use crate::text_zoom::scaled_px;
use crate::theme::{self, Palette};

const NOTE_WIDTH: f32 = 720.;

impl ReviewView {
    pub(super) fn render_inline_comment(
        &self,
        row: usize,
        anchor: LineRef,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let body = self
            .comments
            .get(&anchor)
            .map(|comment| comment.body.as_str())
            .unwrap_or_default();
        let accent = self.review.mode.get_mode_colors(palette).accent;
        self.render_note_row()
            .child(
                render_note_card(("inline-comment", row), accent, palette)
                    .group("inline-comment")
                    .items_start()
                    .gap_2()
                    .on_click(cx.listener(move |view, _, window, cx| {
                        view.open_comment_editor(anchor, window, cx)
                    }))
                    .children(self.render_pulse(Some(anchor), palette))
                    .child(render_comment_body(
                        body,
                        self.get_draft_original(anchor),
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(scaled_px(12.5))
                            .text_color(rgb(palette.text)),
                    ))
                    .child(
                        render_comment_actions(anchor, palette, cx)
                            .flex_none()
                            .invisible()
                            .group_hover("inline-comment", Styled::visible),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_inline_thread(
        &self,
        row: usize,
        thread: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let placed = &self.threads[thread];
        self.render_note_row()
            .child(
                render_note_card(("inline-thread", row), palette.github_mark, palette)
                    .flex_col()
                    .gap_1()
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.reveal_card(PanelItem::Thread(thread), cx)
                    }))
                    .children(self.render_pulse(placed.anchor, palette))
                    .child(self.render_thread_messages(placed, palette))
                    .child(self.render_thread_reply(thread, palette, cx)),
            )
            .into_any_element()
    }

    pub(super) fn render_thread_messages(&self, placed: &PlacedThread, palette: &Palette) -> Div {
        div()
            .flex()
            .flex_col()
            .gap_1()
            .when(
                placed.thread.resolved || self.resolves.contains(&placed.thread.id),
                |comments| comments.opacity(theme::RESOLVED_OPACITY),
            )
            .children(placed.thread.comments.iter().map(|comment| {
                div()
                    .flex()
                    .gap_2()
                    .text_size(scaled_px(12.))
                    .child(
                        div()
                            .flex_none()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(comment.author.clone()),
                    )
                    .child(render_comment_body(
                        &comment.body,
                        placed.get_original(&comment.body),
                        div().flex_1().min_w_0().text_color(rgb(palette.text_muted)),
                    ))
            }))
    }

    pub(super) fn render_thread_reply(
        &self,
        thread: usize,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(self.render_reply_box(thread, &self.threads[thread], true, palette, cx))
    }

    pub(super) fn render_editor(&self, palette: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(editor) = self.editor.as_ref() else {
            return div().into_any_element();
        };
        let badge = editor.badge;
        let selected_label = badge.map(|badge| badge.label.name);
        let selected_decoration = badge
            .and_then(|badge| badge.decoration)
            .map(|decoration| decoration.name);
        let suggestable = self.can_suggest();
        self.render_note_row()
            .child(
                div()
                    .key_context("CommentEditor")
                    .on_action(cx.listener(|view, _: &SuggestChange, window, cx| {
                        view.insert_suggestion(window, cx)
                    }))
                    .max_w(px(NOTE_WIDTH))
                    .p_2()
                    .rounded_lg()
                    .bg(rgb(palette.surface))
                    .border_1()
                    .border_color(rgb(palette.border_muted))
                    .flex()
                    .flex_col()
                    .gap_1p5()
                    .child(
                        div()
                            .flex()
                            .items_start()
                            .gap_2()
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .gap_1()
                                    .flex_1()
                                    .min_w_0()
                                    .children(LABELS.iter().map(|&label| {
                                        render_badge_chip(
                                            label,
                                            selected_label == Some(label.name),
                                            true,
                                            palette,
                                        )
                                        .on_click(
                                            cx.listener(move |view, _, _, cx| {
                                                view.toggle_badge_label(label, cx)
                                            }),
                                        )
                                    }))
                                    .child(render_divider(palette).mx_1())
                                    .children(DECORATIONS.iter().map(|&decoration| {
                                        render_badge_chip(
                                            decoration,
                                            selected_decoration == Some(decoration.name),
                                            badge.is_some(),
                                            palette,
                                        )
                                        .when(
                                            badge.is_some(),
                                            |chip| {
                                                chip.on_click(cx.listener(move |view, _, _, cx| {
                                                    view.toggle_badge_decoration(decoration, cx)
                                                }))
                                            },
                                        )
                                    })),
                            )
                            .when(suggestable, |row| {
                                row.child(
                                    render_button(
                                        "suggest-change",
                                        ButtonSize::Small,
                                        true,
                                        palette,
                                    )
                                    .bg(transparent_black())
                                    .on_click(cx.listener(|view, _, window, cx| {
                                        view.insert_suggestion(window, cx)
                                    }))
                                    .child("Suggest change"),
                                )
                            })
                            .child(
                                render_button("close-editor", ButtonSize::Small, true, palette)
                                    .bg(transparent_black())
                                    .w(scaled_px(24.))
                                    .px_0()
                                    .justify_center()
                                    .on_click(cx.listener(|view, _, _, cx| view.close_editor(cx)))
                                    .child("×"),
                            ),
                    )
                    .child(self.render_comment_input(
                        &editor.input,
                        |view, _, cx| view.save_editor(cx),
                        |view, _, cx| view.close_editor(cx),
                        cx,
                    ))
                    .child(
                        div()
                            .text_size(scaled_px(11.))
                            .text_color(rgb(palette.text_faint))
                            .child(if suggestable {
                                "⌘Enter to save · ⌘G to suggest · Esc to cancel"
                            } else {
                                "⌘Enter to save · Esc to cancel"
                            }),
                    ),
            )
            .into_any_element()
    }

    pub(super) fn render_pulse(
        &self,
        anchor: Option<LineRef>,
        palette: &Palette,
    ) -> Option<impl IntoElement> {
        self.flash.filter(|flash| Some(*flash) == anchor).map(|_| {
            div()
                .absolute()
                .inset_0()
                .rounded_md()
                .bg(rgba(palette.flash_line))
                .with_animation(
                    ("pulse", self.flash_count),
                    Animation::new(PULSE_DURATION).with_easing(bounce(ease_in_out)),
                    Styled::opacity,
                )
        })
    }

    pub(super) fn render_note_row(&self) -> Div {
        div().pl(px(self.get_gutter_width())).pr_4().py_1()
    }
}

pub(super) fn render_note_card(
    id: impl Into<ElementId>,
    border_color: u32,
    palette: &Palette,
) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .max_w(px(NOTE_WIDTH))
        .flex()
        .px_2p5()
        .py_1p5()
        .rounded_md()
        .bg(rgb(palette.surface))
        .border_l_2()
        .border_color(rgb(border_color))
        .cursor_pointer()
        .hover(|style| style.bg(rgb(palette.hover)))
}
