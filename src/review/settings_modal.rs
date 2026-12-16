use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, IntoElement, ParentElement, SharedString,
    Styled, Window, div, prelude::*, px, rgb, rgba,
};
use gpui_component::input::InputState;

use crate::button::{Segment, render_segmented, render_small_button};
use crate::review::{ReviewView, render_comment_input};
use crate::settings::{
    ATTENTION_AUTO_ENV, ATTENTION_ENV, DEFAULT_EDITOR, EDITOR_ENV, OMP_ATTENTION_COMMAND,
    get_settings, load_settings, read_env, write_user_settings,
};
use crate::theme::{self, Palette};

pub(super) struct SettingsModal {
    editor: Entity<InputState>,
    attention_command: Entity<InputState>,
    attention_auto: bool,
    error: Option<SharedString>,
}

impl ReviewView {
    pub(super) fn open_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = get_settings();
        let editor = create_settings_input(DEFAULT_EDITOR, &settings.editor, window, cx);
        let attention_command = create_settings_input(
            settings
                .default_attention_command
                .unwrap_or(OMP_ATTENTION_COMMAND),
            settings.attention_command.as_deref().unwrap_or_default(),
            window,
            cx,
        );
        window.focus(&editor.read(cx).focus_handle(cx));
        self.settings_modal = Some(SettingsModal {
            editor,
            attention_command,
            attention_auto: settings.attention_auto,
            error: None,
        });
        cx.notify();
    }

    pub(super) fn close_settings_modal(&mut self, cx: &mut Context<Self>) {
        self.settings_modal = None;
        cx.notify();
    }

    fn set_attention_auto(&mut self, attention_auto: bool, cx: &mut Context<Self>) {
        self.settings_modal = self.settings_modal.take().map(|modal| SettingsModal {
            attention_auto,
            ..modal
        });
        cx.notify();
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        let Some(modal) = self.settings_modal.as_ref() else {
            return;
        };
        let result = write_user_settings(
            &modal.editor.read(cx).value(),
            &modal.attention_command.read(cx).value(),
            modal.attention_auto,
        )
        .and_then(|()| load_settings());
        self.settings_modal = result.err().and_then(|error| {
            self.settings_modal.take().map(|modal| SettingsModal {
                error: Some(error.into()),
                ..modal
            })
        });
        cx.notify();
    }

    pub(super) fn render_settings_modal(
        &self,
        palette: &'static Palette,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let modal = self.settings_modal.as_ref()?;
        let segments: Vec<Segment> = [("Off", false), ("On", true)]
            .into_iter()
            .map(|(label, attention_auto)| Segment {
                label: label.into(),
                selected: attention_auto == modal.attention_auto,
                on_click: Box::new(
                    cx.listener(move |view, _, _, cx| view.set_attention_auto(attention_auto, cx)),
                ),
            })
            .collect();
        Some(
            div()
                .id("settings-modal")
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000066))
                .on_click(cx.listener(|view, _, _, cx| view.close_settings_modal(cx)))
                .child(
                    div()
                        .id("settings-modal-card")
                        .occlude()
                        .w(px(420.))
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .rounded(px(theme::CARD_RADIUS))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                        .child(div().font_weight(FontWeight::SEMIBOLD).child("Settings"))
                        .child(render_field(
                            "Editor command",
                            EDITOR_ENV,
                            render_text_field(&modal.editor, palette, cx),
                            palette,
                        ))
                        .child(render_field(
                            "Attention command",
                            ATTENTION_ENV,
                            render_text_field(&modal.attention_command, palette, cx),
                            palette,
                        ))
                        .child(render_field(
                            "Run attention after each load",
                            ATTENTION_AUTO_ENV,
                            div()
                                .flex()
                                .child(render_segmented("attention-auto", segments, palette))
                                .into_any_element(),
                            palette,
                        ))
                        .when_some(modal.error.clone(), |card, error| {
                            card.child(div().text_color(rgb(palette.removed_text)).child(error))
                        })
                        .child(
                            div()
                                .flex()
                                .justify_end()
                                .gap_2()
                                .child(render_small_button(
                                    "settings-modal-cancel",
                                    "Cancel",
                                    palette,
                                    cx.listener(|view, _, _, cx| view.close_settings_modal(cx)),
                                ))
                                .child(render_small_button(
                                    "settings-modal-save",
                                    "Save",
                                    palette,
                                    cx.listener(|view, _, _, cx| view.save_settings(cx)),
                                )),
                        ),
                ),
        )
    }
}

fn create_settings_input(
    placeholder: &'static str,
    content: &str,
    window: &mut Window,
    cx: &mut Context<ReviewView>,
) -> Entity<InputState> {
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(content.to_string())
    })
}

fn render_text_field(
    input: &Entity<InputState>,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> AnyElement {
    div()
        .px_2p5()
        .py_2()
        .rounded_lg()
        .bg(rgb(palette.surface))
        .child(render_comment_input(
            input,
            |view, _, cx| view.save_settings(cx),
            |view, _, cx| view.close_settings_modal(cx),
            cx,
        ))
        .into_any_element()
}

fn render_field(
    label: &'static str,
    env_name: &'static str,
    control: AnyElement,
    palette: &Palette,
) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .text_size(px(12.))
                .text_color(rgb(palette.text))
                .child(label),
        )
        .child(control)
        .when(read_env(env_name).is_some(), |field| {
            field.child(
                div()
                    .text_size(px(11.))
                    .text_color(rgb(palette.text_muted))
                    .child(format!("Overridden by {env_name}")),
            )
        })
}
