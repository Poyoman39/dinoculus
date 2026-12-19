#[cfg(not(target_os = "macos"))]
use std::rc::Rc;

use gpui::{Context, Div, Stateful, Window, prelude::*};
#[cfg(not(target_os = "macos"))]
use gpui::{Entity, SharedString, div, rgb};
#[cfg(not(target_os = "macos"))]
use gpui_component::menu::{ContextMenuExt, PopupMenuItem};
#[cfg(not(target_os = "macos"))]
use gpui_component::{ActiveTheme, Icon, IconName};

use crate::diff::LineRef;
use crate::review::ReviewView;
use crate::settings::get_settings;
#[cfg(not(target_os = "macos"))]
use crate::text_zoom::scaled_px;
use crate::theme::Palette;

#[cfg(target_os = "macos")]
const LINE_ACTION_SYMBOLS: [&str; 3] =
    ["arrow.up.forward.square", "plus.bubble", "magnifyingglass"];

#[cfg(not(target_os = "macos"))]
const LINE_ACTION_ICONS: [IconName; 3] = [IconName::ExternalLink, IconName::Plus, IconName::Search];

impl ReviewView {
    fn run_line_action(
        &mut self,
        action: usize,
        anchor: LineRef,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            0 => {
                self.cancel_selection(cx);
                self.release_text_selection();
                self.open_in_editor(anchor, cx);
            }
            1 => self.comment_line(anchor, window, cx),
            _ => self.open_search(self.find_selected_text(), window, cx),
        }
    }
}

fn get_line_action_labels() -> [String; 3] {
    [
        format!("Open in {}", get_settings().editor),
        "Comment line".to_string(),
        "Find word".to_string(),
    ]
}

#[cfg(target_os = "macos")]
pub(super) fn attach_line_menu(
    row: Stateful<Div>,
    anchor: LineRef,
    _: &Palette,
    cx: &mut Context<ReviewView>,
) -> Stateful<Div> {
    row.on_mouse_down(
        gpui::MouseButton::Right,
        cx.listener(move |_, _, window, cx| {
            let labels = get_line_action_labels();
            cx.spawn_in(window, async move |view, cx| {
                if let Some(action) = crate::native_menu::show_context_menu(
                    labels.into_iter().zip(LINE_ACTION_SYMBOLS),
                ) {
                    view.update_in(cx, |view, window, cx| {
                        view.run_line_action(action, anchor, window, cx)
                    })
                    .ok();
                }
            })
            .detach();
        }),
    )
}

#[cfg(not(target_os = "macos"))]
pub(super) fn attach_line_menu(
    row: Stateful<Div>,
    anchor: LineRef,
    palette: &Palette,
    cx: &mut Context<ReviewView>,
) -> Stateful<Div> {
    let view = cx.entity();
    let icon_color = palette.text_muted;
    row.child(div().absolute().inset_0().context_menu(move |menu, _, _| {
        get_line_action_labels()
            .into_iter()
            .zip(LINE_ACTION_ICONS)
            .enumerate()
            .fold(menu, |menu, (action, (label, icon))| {
                menu.item(
                    build_menu_item(label, view.clone(), move |view, window, cx| {
                        view.run_line_action(action, anchor, window, cx)
                    })
                    .icon(Icon::new(icon).text_color(rgb(icon_color))),
                )
            })
    }))
}

#[cfg(not(target_os = "macos"))]
pub(super) fn build_menu_item(
    label: impl Into<SharedString>,
    view: Entity<ReviewView>,
    command: impl Fn(&mut ReviewView, &mut Window, &mut Context<ReviewView>) + 'static,
) -> PopupMenuItem {
    let label = label.into();
    let command = Rc::new(command);
    PopupMenuItem::element(move |_, cx| {
        div()
            .font_family(cx.theme().font_family.clone())
            .text_size(scaled_px(13.))
            .child(label.clone())
    })
    .on_click(move |_, window, cx| {
        let view = view.clone();
        let command = command.clone();
        window.defer(cx, move |window, cx| {
            view.update(cx, |view, cx| command(view, window, cx))
        })
    })
}
