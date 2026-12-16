use std::iter::once;

use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, IntoElement, ParentElement, SharedString,
    Styled, Window, div, prelude::*, px, rgb, rgba,
};
use gpui_component::input::{Enter, Escape, Input, InputState};
use gpui_component::switch::Switch;

use crate::button::render_small_button;
use crate::review::ReviewView;
use crate::settings::{
    ATTENTION_AUTO_ENV, ATTENTION_AUTO_SORT_ENV, ATTENTION_ENV, DEFAULT_EDITOR, EDITOR_ENV,
    OMP_ATTENTION_COMMAND, get_settings, load_settings, read_env, write_user_settings,
};
use crate::theme::{self, Palette};

type SetToggle = fn(&mut ReviewView, bool, &mut Context<ReviewView>);

pub(super) struct SettingsModal {
    editor: Entity<InputState>,
    attention_command: Entity<InputState>,
    attention_auto: bool,
    attention_auto_sort: bool,
    error: Option<SharedString>,
}

struct Toggle {
    id: &'static str,
    title: &'static str,
    description: &'static str,
    env_name: &'static str,
    value: bool,
    set: SetToggle,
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
            attention_auto_sort: settings.attention_auto_sort,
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

    fn set_attention_auto_sort(&mut self, attention_auto_sort: bool, cx: &mut Context<Self>) {
        self.settings_modal = self.settings_modal.take().map(|modal| SettingsModal {
            attention_auto_sort,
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
            modal.attention_auto_sort,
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
        let attention_rows: Vec<AnyElement> = once(render_input_row(
            "Attention command",
            ATTENTION_ENV,
            &modal.attention_command,
            palette,
        ))
        .chain(
            list_toggles(modal)
                .into_iter()
                .map(|toggle| render_toggle_row(toggle, palette, cx)),
        )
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
                        .w(px(480.))
                        .p_4()
                        .flex()
                        .flex_col()
                        .gap_3()
                        .rounded(px(theme::CARD_RADIUS))
                        .border_1()
                        .border_color(rgb(palette.border))
                        .bg(rgb(palette.card))
                        .capture_action(cx.listener(|view, action: &Enter, _, cx| {
                            if action.secondary {
                                cx.stop_propagation();
                                view.save_settings(cx);
                            }
                        }))
                        .on_action(
                            cx.listener(|view, _: &Escape, _, cx| view.close_settings_modal(cx)),
                        )
                        .child(div().font_weight(FontWeight::SEMIBOLD).child("Settings"))
                        .child(render_section(
                            "Editor",
                            vec![render_input_row(
                                "Editor command",
                                EDITOR_ENV,
                                &modal.editor,
                                palette,
                            )],
                            palette,
                        ))
                        .child(render_section("Attention", attention_rows, palette))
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

fn list_toggles(modal: &SettingsModal) -> [Toggle; 2] {
    [
        Toggle {
            id: "attention-auto",
            title: "Run attention after each load",
            description: "Starts the analysis whenever a diff loads.",
            env_name: ATTENTION_AUTO_ENV,
            value: modal.attention_auto,
            set: ReviewView::set_attention_auto,
        },
        Toggle {
            id: "attention-auto-sort",
            title: "Auto sort by attention once available",
            description: "Reorders the file list when scores arrive.",
            env_name: ATTENTION_AUTO_SORT_ENV,
            value: modal.attention_auto_sort,
            set: ReviewView::set_attention_auto_sort,
        },
    ]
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

fn render_section(title: &'static str, rows: Vec<AnyElement>, palette: &Palette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .text_size(px(12.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(palette.text_muted))
                .child(title),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .rounded_lg()
                .border_1()
                .border_color(rgb(palette.border_muted))
                .bg(rgb(palette.surface))
                .children(rows.into_iter().enumerate().map(|(index, row)| {
                    div()
                        .when(index > 0, |row_box| {
                            row_box.border_t_1().border_color(rgb(palette.border_muted))
                        })
                        .child(row)
                })),
        )
        .into_any_element()
}

fn render_input_row(
    title: &'static str,
    env_name: &'static str,
    input: &Entity<InputState>,
    palette: &Palette,
) -> AnyElement {
    render_row(
        title,
        describe_override(env_name),
        Input::new(input)
            .h_auto()
            .px_2()
            .py_1p5()
            .text_size(px(13.))
            .line_height(px(20.))
            .into_any_element(),
        true,
        palette,
    )
}

fn render_toggle_row(
    toggle: Toggle,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> AnyElement {
    let set = toggle.set;
    render_row(
        toggle.title,
        describe_override(toggle.env_name).or_else(|| Some(toggle.description.to_string())),
        Switch::new(toggle.id)
            .checked(toggle.value)
            .on_click(cx.listener(move |view, checked: &bool, _, cx| set(view, *checked, cx)))
            .into_any_element(),
        false,
        palette,
    )
}

fn render_row(
    title: &'static str,
    description: Option<String>,
    control: AnyElement,
    fills: bool,
    palette: &Palette,
) -> AnyElement {
    let text = div()
        .flex()
        .flex_col()
        .gap_0p5()
        .child(
            div()
                .text_size(px(13.))
                .text_color(rgb(palette.text))
                .child(title),
        )
        .children(description.map(|line| {
            div()
                .text_size(px(11.))
                .text_color(rgb(palette.text_muted))
                .child(line)
        }));
    let control_box = div().child(control);
    let (text, control_box) = if fills {
        (text.flex_none(), control_box.flex_1().min_w_0())
    } else {
        (text.flex_1().min_w_0(), control_box.flex_none())
    };
    div()
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .child(text)
        .child(control_box)
        .into_any_element()
}

fn describe_override(env_name: &'static str) -> Option<String> {
    read_env(env_name)
        .is_some()
        .then(|| format!("Overridden by {env_name}"))
}
