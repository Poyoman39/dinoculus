use cpui::Ui;

use crate::review::attention_sort::SORT_MODES;
use crate::review::{FocusTarget, ReviewView};
use crate::settings::{SortMode, get_settings, load_settings, read_env, write_user_settings};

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
    if let Some(modal) = view.settings_modal.as_mut() {
        ui.text_input(&mut modal.editor);
    }
}

fn describe_override(env_name: &'static str) -> Option<String> {
    read_env(env_name)
        .is_some()
        .then(|| format!("Overridden by {env_name}"))
}
