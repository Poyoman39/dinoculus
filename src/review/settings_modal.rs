use gpui::{
    AnyElement, Context, Corners, Entity, Focusable, FontWeight, IntoElement, ParentElement,
    Pixels, SharedString, Styled, Window, div, prelude::*, px, rgb, rgba,
};
#[cfg(not(target_os = "macos"))]
use gpui_component::Sizable;
#[cfg(not(target_os = "macos"))]
use gpui_component::button::Button;
use gpui_component::input::{Enter, Escape, Input, InputState};
#[cfg(not(target_os = "macos"))]
use gpui_component::menu::DropdownMenu;

use crate::button::{ButtonSize, render_button, render_small_button};
use crate::review::ReviewView;
#[cfg(not(target_os = "macos"))]
use crate::review::attention_sort::build_choice_menu;
#[cfg(target_os = "macos")]
use crate::review::attention_sort::open_choice_menu;
use crate::review::attention_sort::{SORT_MODES, get_sort_label, list_default_sort_choices};
use crate::settings::{
    DEFAULT_EDITOR, DEFAULT_SORT_ENV, EDITOR_ENV, FontSize, MAX_FONT_SIZE, MIN_FONT_SIZE, SortMode,
    get_settings, load_settings, read_env, write_user_settings,
};
use crate::text_zoom::{self, ZoomDirection};
use crate::theme::{self, Palette};
use crate::window_chrome;

pub(super) struct SettingsModal {
    editor: Entity<InputState>,
    default_sort: SortMode,
    font_size_on_open: FontSize,
    error: Option<SharedString>,
}

impl ReviewView {
    pub(super) fn open_settings_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = get_settings();
        let editor = create_settings_input(DEFAULT_EDITOR, &settings.editor, window, cx);
        window.focus(&editor.read(cx).focus_handle(cx), cx);
        self.settings_modal = Some(SettingsModal {
            editor,
            default_sort: settings.default_sort,
            font_size_on_open: settings.font_size,
            error: None,
        });
        cx.notify();
    }

    pub(super) fn close_settings_modal(&mut self, cx: &mut Context<Self>) {
        let font_size = self
            .settings_modal
            .as_ref()
            .map(|modal| modal.font_size_on_open);
        self.settings_modal = None;
        if let Some(font_size) = font_size {
            self.apply_font_size(font_size, cx);
        }
        cx.notify();
    }

    fn pick_default_sort(&mut self, choice: usize, cx: &mut Context<Self>) {
        self.settings_modal = self.settings_modal.take().map(|modal| SettingsModal {
            default_sort: SORT_MODES
                .get(choice)
                .copied()
                .unwrap_or(modal.default_sort),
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
            modal.default_sort,
            text_zoom::current(),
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
        radii: Corners<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let modal = self.settings_modal.as_ref()?;
        let default_sort_row = render_default_sort_row(modal.default_sort, palette, cx);
        let font_size_row = render_font_size_row(palette, cx);
        Some(
            window_chrome::apply_radii(div(), radii)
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
                        .w(text_zoom::scaled_px(480.))
                        .max_w_full()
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
                        .child(render_section(
                            "Review",
                            vec![default_sort_row, font_size_row],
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

fn render_section(title: &'static str, rows: Vec<AnyElement>, palette: &Palette) -> AnyElement {
    div()
        .flex()
        .flex_col()
        .gap_1p5()
        .child(
            div()
                .text_size(text_zoom::scaled_px(12.))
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
            .text_size(text_zoom::scaled_px(13.))
            .line_height(text_zoom::scaled_px(20.))
            .into_any_element(),
        true,
        palette,
    )
}

fn render_font_size_row(palette: &Palette, cx: &mut Context<ReviewView>) -> AnyElement {
    let font_size = text_zoom::current();
    let can_decrease = i64::from(font_size.get()) > MIN_FONT_SIZE;
    let can_increase = i64::from(font_size.get()) < MAX_FONT_SIZE;
    let control = div()
        .flex()
        .items_center()
        .gap_2()
        .child(
            render_button(
                "settings-font-size-decrease",
                ButtonSize::Small,
                can_decrease,
                palette,
            )
            .when(can_decrease, |button| {
                button.on_click(cx.listener(|view, _, _, cx| {
                    view.zoom_text(ZoomDirection::Out, cx);
                }))
            })
            .child("−"),
        )
        .child(
            div()
                .min_w(text_zoom::scaled_px(52.))
                .text_center()
                .child(format!("{} px", font_size.get())),
        )
        .child(
            render_button(
                "settings-font-size-increase",
                ButtonSize::Small,
                can_increase,
                palette,
            )
            .when(can_increase, |button| {
                button.on_click(cx.listener(|view, _, _, cx| {
                    view.zoom_text(ZoomDirection::In, cx);
                }))
            })
            .child("+"),
        )
        .into_any_element();
    render_row(
        "Font size",
        Some(format!(
            "{MIN_FONT_SIZE}–{MAX_FONT_SIZE} px · all interface text scales · Save to persist"
        )),
        control,
        false,
        palette,
    )
}

fn render_default_sort_row(
    default_sort: SortMode,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> AnyElement {
    render_row(
        "Default sort",
        describe_override(DEFAULT_SORT_ENV)
            .or_else(|| Some("Applied when scores or the guide arrive.".to_string())),
        render_default_sort_button(default_sort, palette, cx),
        false,
        palette,
    )
}

#[cfg(target_os = "macos")]
fn render_default_sort_button(
    default_sort: SortMode,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> AnyElement {
    render_small_button(
        "settings-default-sort",
        get_sort_label(default_sort),
        palette,
        cx.listener(move |_, _, window, cx| {
            open_choice_menu(
                list_default_sort_choices(default_sort),
                ReviewView::pick_default_sort,
                window,
                cx,
            )
        }),
    )
    .into_any_element()
}

#[cfg(not(target_os = "macos"))]
fn render_default_sort_button(
    default_sort: SortMode,
    _: &Palette,
    cx: &mut Context<ReviewView>,
) -> AnyElement {
    let view = cx.entity();
    Button::new("settings-default-sort")
        .small()
        .label(get_sort_label(default_sort))
        .dropdown_menu(move |menu, _, _| {
            build_choice_menu(
                menu,
                &view,
                list_default_sort_choices(default_sort),
                ReviewView::pick_default_sort,
            )
        })
        .into_any_element()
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
                .text_size(text_zoom::scaled_px(13.))
                .text_color(rgb(palette.text))
                .child(title),
        )
        .children(description.map(|line| {
            div()
                .text_size(text_zoom::scaled_px(11.))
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
