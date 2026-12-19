use cpui::Ui;

use crate::button;
#[cfg(target_os = "macos")]
use crate::native_menu;
use crate::review::attention_sort::{
    SORT_MODES, get_sort_label, list_default_sort_choices, show_choice_menu,
};
use crate::review::submit_modal::{sync_dialog, take_mod_enter};
use crate::review::{FocusTarget, ReviewView};
use crate::settings::{
    DEFAULT_EDITOR, DEFAULT_SORT_ENV, EDITOR_ENV, SortMode, get_settings, load_settings, read_env,
    write_user_settings,
};
use crate::theme;

const SETTINGS_DIALOG: &str = "settings";
const SECTION_TITLE_SIZE: f32 = 12.;
const DESCRIPTION_SIZE: f32 = 11.;
const DEFAULT_SORT_HINT: &str = "Applied when scores or the guide arrive.";

enum SettingsEvent {
    Idle,
    PickSort(usize),
    Save,
    Close,
}

pub(super) struct SettingsModal {
    editor: String,
    default_sort: SortMode,
    error: Option<String>,
}

impl ReviewView {
    pub(super) fn open_settings_modal(&mut self) {
        let settings = get_settings();
        self.settings_modal = Some(SettingsModal {
            editor: settings.editor.clone(),
            default_sort: settings.default_sort,
            error: None,
        });
        self.focus_request = Some(FocusTarget::Settings);
    }

    pub(super) fn close_settings_modal(&mut self) {
        self.settings_modal = None;
    }

    pub(super) fn pick_default_sort(&mut self, choice: usize) {
        self.settings_modal = self.settings_modal.take().map(|modal| SettingsModal {
            default_sort: SORT_MODES
                .get(choice)
                .copied()
                .unwrap_or(modal.default_sort),
            ..modal
        });
    }

    fn save_settings(&mut self) {
        let Some(modal) = self.settings_modal.as_ref() else {
            return;
        };
        let result =
            write_user_settings(&modal.editor, modal.default_sort).and_then(|()| load_settings());
        self.settings_modal = result.err().and_then(|error| {
            self.settings_modal.take().map(|modal| SettingsModal {
                error: Some(error),
                ..modal
            })
        });
    }
}

pub(super) fn show(view: &mut ReviewView, ui: &mut Ui<'_>) {
    #[cfg(target_os = "macos")]
    open_from_app_menu(view, ui);
    sync_dialog(ui, SETTINGS_DIALOG, view.settings_modal.is_some());
    let focus = view.focus_request == Some(FocusTarget::Settings);
    let event = ui
        .dialog(SETTINGS_DIALOG)
        .title("Settings")
        .children(|ui| show_settings_body(view.settings_modal.as_mut(), ui, focus));
    if event.is_some() && focus {
        view.focus_request = None;
    }
    match event.unwrap_or(SettingsEvent::Idle) {
        SettingsEvent::Idle => {}
        SettingsEvent::PickSort(choice) => view.pick_default_sort(choice),
        SettingsEvent::Save => view.save_settings(),
        SettingsEvent::Close => view.close_settings_modal(),
    }
    if ui.dialog_dismissed(SETTINGS_DIALOG) {
        view.close_settings_modal();
    }
}

#[cfg(target_os = "macos")]
fn open_from_app_menu(view: &mut ReviewView, ui: &Ui<'_>) {
    let requested = native_menu::take_settings_request(|| ui.waker());
    if requested && view.submit_modal.is_none() && view.settings_modal.is_none() {
        view.open_settings_modal();
    }
}

fn show_settings_body(
    modal: Option<&mut SettingsModal>,
    ui: &mut Ui<'_>,
    focus: bool,
) -> SettingsEvent {
    let Some(modal) = modal else {
        return SettingsEvent::Idle;
    };
    let mod_enter_pressed = take_mod_enter(ui);
    show_section(ui, "Editor", |ui| {
        show_setting_row(
            ui,
            "Editor command",
            describe_override(EDITOR_ENV),
            true,
            |ui| {
                let input = ui
                    .text_input(&mut modal.editor)
                    .placeholder(DEFAULT_EDITOR)
                    .response();
                if focus {
                    ui.focus(&input);
                }
            },
        );
    });
    let default_sort = modal.default_sort;
    let picked_sort = show_section(ui, "Review", |ui| {
        let description =
            describe_override(DEFAULT_SORT_ENV).or_else(|| Some(DEFAULT_SORT_HINT.to_string()));
        show_setting_row(ui, "Default sort", description, false, |ui| {
            show_default_sort_menu(ui, default_sort)
        })
    });
    if let Some(error) = modal.error.as_deref() {
        let palette = theme::get_palette(ui);
        ui.text(error).text_color(theme::rgb(palette.removed_text));
    }
    let (cancelled, saved) = ui.row().w_fill().justify_end().gap(8).children(|ui| {
        let cancelled = button::show_small_button(ui, "Cancel").clicked();
        let saved = button::show_small_button(ui, "Save").clicked();
        (cancelled, saved)
    });
    if mod_enter_pressed || saved {
        SettingsEvent::Save
    } else if cancelled {
        SettingsEvent::Close
    } else {
        picked_sort.map_or(SettingsEvent::Idle, SettingsEvent::PickSort)
    }
}

fn show_section<R>(ui: &mut Ui<'_>, title: &str, content: impl FnOnce(&mut Ui<'_>) -> R) -> R {
    let palette = theme::get_palette(ui);
    ui.column().w_fill().gap(6).children(|ui| {
        ui.text(title)
            .text_size(SECTION_TITLE_SIZE)
            .font_semibold()
            .text_color(theme::rgb(palette.text_muted));
        ui.column()
            .w_fill()
            .rounded_lg()
            .border(1, theme::rgb(palette.border_muted))
            .bg(theme::rgb(palette.surface))
            .children(content)
    })
}

fn show_setting_row<R>(
    ui: &mut Ui<'_>,
    title: &str,
    description: Option<String>,
    fills: bool,
    control: impl FnOnce(&mut Ui<'_>) -> R,
) -> R {
    let palette = theme::get_palette(ui);
    ui.row().w_fill().gap(12).px(12).py(8).children(|ui| {
        ui.column()
            .gap(2)
            .when(!fills, |text| text.w_fill())
            .children(|ui| {
                ui.text(title)
                    .text_size(theme::BODY_SIZE)
                    .text_color(theme::rgb(palette.text));
                if let Some(line) = description.as_deref() {
                    ui.text(line)
                        .text_size(DESCRIPTION_SIZE)
                        .text_color(theme::rgb(palette.text_muted));
                }
            });
        ui.row()
            .when(fills, |control_box| control_box.w_fill())
            .children(control)
    })
}

fn show_default_sort_menu(ui: &mut Ui<'_>, default_sort: SortMode) -> Option<usize> {
    let trigger = button::show_small_button(ui, get_sort_label(default_sort));
    show_choice_menu(ui, &trigger, list_default_sort_choices(default_sort))
}

fn describe_override(env_name: &'static str) -> Option<String> {
    read_env(env_name)
        .is_some()
        .then(|| format!("Overridden by {env_name}"))
}
