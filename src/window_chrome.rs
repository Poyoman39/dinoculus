use gpui::{
    AnyElement, App, Bounds, Corners, Decorations, InteractiveElement, IntoElement,
    MAX_BUTTONS_PER_SIDE, MouseButton, ParentElement, Pixels, Role, Size,
    StatefulInteractiveElement, Styled, Tiling, Window, WindowBackgroundAppearance, WindowButton,
    WindowButtonLayout, WindowControls, div, point, px, rgb,
};
use gpui_component::{Icon, IconName, window_corner_radii, window_paddings};

use crate::theme::Palette;

const RESIZE_HIT_SIZE: i32 = 4;
pub const CUSTOM_TITLE_BAR_HEIGHT: Pixels = px(44.);
const CONTROL_HIT_SIZE: f32 = 34.;
const CONTROL_VISUAL_SIZE: f32 = 24.;
const CONTROL_ICON_SIZE: f32 = 12.;
const CONTROL_TOP_INSET: f32 = 5.;
const CONTROL_RIGHT_INSET: f32 = 12.;
const CONTROL_GROUP_GAP: f32 = 8.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum WindowControlSide {
    Left,
    Right,
}

impl WindowControlSide {
    fn as_str(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

#[derive(PartialEq)]
struct Geometry {
    decorations: Decorations,
    size: Size<Pixels>,
    scale_factor: f32,
    maximized: bool,
    fullscreen: bool,
    radii: Corners<Pixels>,
}

#[derive(Default)]
struct GeometryCache(Option<Geometry>);

pub fn is_client_decorated(window: &Window) -> bool {
    cfg!(target_os = "linux") && matches!(window.window_decorations(), Decorations::Client { .. })
}

fn is_tiled(decorations: Decorations) -> bool {
    match decorations {
        Decorations::Client { tiling } => tiling != Tiling::default(),
        Decorations::Server => false,
    }
}

fn uses_rounded_input(decorations: Decorations, maximized: bool, fullscreen: bool) -> bool {
    matches!(decorations, Decorations::Client { .. })
        && !is_tiled(decorations)
        && !maximized
        && !fullscreen
}

/// Keeps a custom control's press from starting the stock TitleBar's window move.
/// The handler deliberately does not stop propagation, so clicks, double-clicks,
/// and the stock right-click window menu keep their normal dispatch.
pub fn prevent_titlebar_drag<T: InteractiveElement>(element: T) -> T {
    element.on_mouse_down(MouseButton::Left, |_, window, _| {
        if is_client_decorated(window) {
            window.prevent_default();
        }
    })
}

/// Application-owned GNOME-style controls. The stock TitleBar remains responsible
/// for dragging, double-click, the window menu, and the surrounding layout.
pub fn render_window_controls(
    window: &Window,
    cx: &App,
    palette: &Palette,
    side: WindowControlSide,
) -> Option<AnyElement> {
    if !is_client_decorated(window) {
        return None;
    }
    let layout = window_button_layout(cx);
    let buttons = match side {
        WindowControlSide::Left => layout.left,
        WindowControlSide::Right => layout.right,
    };
    let buttons = supported_window_buttons(buttons, window.window_controls());
    if buttons.is_empty() {
        return None;
    }
    let maximized = window.is_maximized();
    let group = window_control_group(side)
        .id(match side {
            WindowControlSide::Left => "window-controls-left",
            WindowControlSide::Right => "window-controls-right",
        })
        .children(
            buttons
                .into_iter()
                .map(|button| render_window_control(button, maximized, palette, side)),
        );
    Some(group.into_any_element())
}

fn window_control_group(side: WindowControlSide) -> gpui::Div {
    let group = div().flex_none().flex().flex_row().items_center().h_full();
    match side {
        WindowControlSide::Left => group.pr(px(CONTROL_GROUP_GAP)),
        WindowControlSide::Right => group.pl(px(CONTROL_GROUP_GAP)).pr(px(CONTROL_RIGHT_INSET)),
    }
}

fn render_window_control(
    button: WindowButton,
    maximized: bool,
    palette: &Palette,
    side: WindowControlSide,
) -> impl IntoElement {
    let (icon, label) = window_control_presentation(button, maximized);
    let id = format!("window-control-{}-{}", side.as_str(), button.id());
    let group = format!("{id}-group");
    div()
        .id(id.clone())
        .group(group.clone())
        .role(Role::Button)
        .aria_label(label)
        .flex_none()
        .w(px(CONTROL_HIT_SIZE))
        .h(px(CONTROL_HIT_SIZE))
        .my(px(CONTROL_TOP_INSET))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .on_mouse_down(MouseButton::Left, |_, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
        })
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            match button {
                WindowButton::Minimize => window.minimize_window(),
                WindowButton::Maximize => window.zoom_window(),
                WindowButton::Close => window.remove_window(),
            }
        })
        .child(
            div()
                .id(format!("{id}-face"))
                .w(px(CONTROL_VISUAL_SIZE))
                .h(px(CONTROL_VISUAL_SIZE))
                .rounded_full()
                .bg(rgb(palette.surface))
                .group_hover(group.clone(), |style| style.bg(rgb(palette.pill_border)))
                .group_active(group, |style| style.bg(rgb(palette.pill_selected)))
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(palette.text))
                .child(Icon::new(icon).size(px(CONTROL_ICON_SIZE))),
        )
}

fn window_control_presentation(button: WindowButton, maximized: bool) -> (IconName, &'static str) {
    match button {
        WindowButton::Minimize => (IconName::WindowMinimize, "Minimize"),
        WindowButton::Maximize if maximized => (IconName::WindowRestore, "Restore"),
        WindowButton::Maximize => (IconName::WindowMaximize, "Maximize"),
        WindowButton::Close => (IconName::WindowClose, "Close"),
    }
}

fn window_button_layout(cx: &App) -> WindowButtonLayout {
    cx.button_layout().unwrap_or(WindowButtonLayout {
        left: [None; MAX_BUTTONS_PER_SIDE],
        right: [
            Some(WindowButton::Minimize),
            Some(WindowButton::Maximize),
            Some(WindowButton::Close),
        ],
    })
}

fn supported_window_buttons(
    buttons: [Option<WindowButton>; MAX_BUTTONS_PER_SIDE],
    controls: WindowControls,
) -> Vec<WindowButton> {
    buttons
        .into_iter()
        .flatten()
        .filter(|button| match *button {
            WindowButton::Minimize => controls.minimize,
            WindowButton::Maximize => controls.maximize,
            WindowButton::Close => true,
        })
        .collect()
}

fn supported_window_button_counts(
    layout: WindowButtonLayout,
    controls: WindowControls,
) -> (usize, usize) {
    (
        supported_window_buttons(layout.left, controls).len(),
        supported_window_buttons(layout.right, controls).len(),
    )
}

pub fn window_controls_width(window: &Window, cx: &App) -> f32 {
    if !is_client_decorated(window) {
        return 0.;
    }
    window_controls_width_for_layout(window_button_layout(cx), window.window_controls())
}

fn window_controls_width_for_layout(layout: WindowButtonLayout, controls: WindowControls) -> f32 {
    let (left, right) = supported_window_button_counts(layout, controls);
    let buttons = (left + right) as f32 * CONTROL_HIT_SIZE;
    let left_gap = if left > 0 { CONTROL_GROUP_GAP } else { 0. };
    let right_insets = if right > 0 {
        CONTROL_GROUP_GAP + CONTROL_RIGHT_INSET
    } else {
        0.
    };
    buttons + left_gap + right_insets
}

pub fn corner_radii(window: &Window, cx: &App) -> Corners<Pixels> {
    if uses_rounded_input(
        window.window_decorations(),
        window.is_maximized(),
        window.is_fullscreen(),
    ) {
        window_corner_radii(window, cx)
    } else {
        Corners::default()
    }
}

pub fn apply_radii<T: Styled>(element: T, radii: Corners<Pixels>) -> T {
    element
        .rounded_tl(radii.top_left)
        .rounded_tr(radii.top_right)
        .rounded_bl(radii.bottom_left)
        .rounded_br(radii.bottom_right)
}

/// Updates native transparency, platform corner effects, and the Wayland input region.
/// Returns the radii that each corner-touching application surface must apply itself.
pub fn update_window(window: &mut Window, cx: &mut App) -> Corners<Pixels> {
    if !cfg!(target_os = "linux") {
        return Corners::default();
    }

    let decorations = window.window_decorations();
    let client = is_client_decorated(window);
    let maximized = window.is_maximized();
    let fullscreen = window.is_fullscreen();
    let radii = corner_radii(window, cx);
    let geometry = Geometry {
        decorations,
        size: window.window_bounds().get_bounds().size,
        scale_factor: window.scale_factor(),
        maximized,
        fullscreen,
        radii,
    };
    let cache = window.use_state(cx, |_, _| GeometryCache::default());
    let changed = cache.read(cx).0.as_ref() != Some(&geometry);
    if changed {
        cache.update(cx, |cache, _| cache.0 = Some(geometry));
        window.set_background_appearance(if client {
            WindowBackgroundAppearance::Transparent
        } else {
            WindowBackgroundAppearance::Opaque
        });
        window.set_client_corner_radii(radii);

        if uses_rounded_input(decorations, maximized, fullscreen) {
            let rects = input_rects(window, radii, decorations);
            window.set_input_region(Some(&rects));
        } else {
            window.set_input_region(None);
        }
    }

    radii
}

fn input_rects(
    window: &Window,
    radii: Corners<Pixels>,
    decorations: Decorations,
) -> Vec<Bounds<Pixels>> {
    let size = window.window_bounds().get_bounds().size;
    let frame = frame_from_size(size, window_paddings(window));
    let tiling = match decorations {
        Decorations::Client { tiling } => tiling,
        Decorations::Server => Tiling::default(),
    };
    input_rects_for_frame(frame, radii, tiling)
        .into_iter()
        .map(|rect| rect.map(|value| px(value as f32)))
        .collect()
}

fn frame_from_size(size: Size<Pixels>, paddings: gpui::Edges<Pixels>) -> Bounds<i32> {
    let left = paddings.left.to_i32();
    let top = paddings.top.to_i32();
    let right = (size.width.to_i32() - paddings.right.to_i32()).max(left);
    let bottom = (size.height.to_i32() - paddings.bottom.to_i32()).max(top);
    Bounds::from_corners(point(left, top), point(right, bottom))
}

fn input_rects_for_frame(
    frame: Bounds<i32>,
    radii: Corners<Pixels>,
    tiling: Tiling,
) -> Vec<Bounds<i32>> {
    let mut rects = rounded_rect_rects(frame, radii);
    let left = frame.left();
    let top = frame.top();
    let right = frame.right();
    let bottom = frame.bottom();
    let hit = RESIZE_HIT_SIZE;

    if !tiling.top {
        rects.push(Bounds::from_corners(
            point(left - hit, top - hit),
            point(right + hit, top + hit),
        ));
    }
    if !tiling.bottom {
        rects.push(Bounds::from_corners(
            point(left - hit, bottom - hit),
            point(right + hit, bottom + hit),
        ));
    }
    if !tiling.left {
        rects.push(Bounds::from_corners(
            point(left - hit, top),
            point(left + hit, bottom),
        ));
    }
    if !tiling.right {
        rects.push(Bounds::from_corners(
            point(right - hit, top),
            point(right + hit, bottom),
        ));
    }

    rects
}

/// Converts a rounded rectangle into the rectangular union accepted by Wayland.
/// Each corner row is computed independently; the middle remains one rectangle.
fn rounded_rect_rects(area: Bounds<i32>, radii: Corners<Pixels>) -> Vec<Bounds<i32>> {
    if area.size.width <= 0 || area.size.height <= 0 {
        return Vec::new();
    }

    let clamp_radius = |radius: Pixels| {
        radius
            .to_i32()
            .max(0)
            .min(area.size.width / 2)
            .min(area.size.height / 2)
    };
    let top_left = clamp_radius(radii.top_left);
    let top_right = clamp_radius(radii.top_right);
    let bottom_left = clamp_radius(radii.bottom_left);
    let bottom_right = clamp_radius(radii.bottom_right);

    let corner_inset = |radius: i32, row: i32| {
        if row >= radius {
            return 0;
        }
        let y = f64::from(radius) - (f64::from(row) + 0.5);
        let x = (f64::from(radius).powi(2) - y * y).sqrt();
        (f64::from(radius) - x - 0.5).ceil() as i32
    };

    let mut rects = Vec::new();
    for (left_radius, right_radius, bottom) in [
        (top_left, top_right, false),
        (bottom_left, bottom_right, true),
    ] {
        for row in 0..left_radius.max(right_radius) {
            let left_inset = corner_inset(left_radius, row);
            let right_inset = corner_inset(right_radius, row);
            let width = area.size.width - left_inset - right_inset;
            if width <= 0 {
                continue;
            }
            let y = if bottom {
                area.origin.y + area.size.height - row - 1
            } else {
                area.origin.y + row
            };
            rects.push(Bounds::new(
                point(area.origin.x + left_inset, y),
                gpui::size(width, 1),
            ));
        }
    }

    let top_height = top_left.max(top_right);
    let bottom_height = bottom_left.max(bottom_right);
    let height = area.size.height - top_height - bottom_height;
    if height > 0 {
        rects.push(Bounds::new(
            point(area.origin.x, area.origin.y + top_height),
            gpui::size(area.size.width, height),
        ));
    }

    rects
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::size;

    fn area(x: i32, y: i32, width: i32, height: i32) -> Bounds<i32> {
        Bounds::new(point(x, y), size(width, height))
    }

    #[test]
    fn square_geometry_is_one_rectangle() {
        let bounds = area(10, 20, 200, 100);
        assert_eq!(rounded_rect_rects(bounds, Corners::default()), vec![bounds]);
        assert_eq!(
            rounded_rect_rects(area(0, 0, 0, 100), Corners::all(px(10.))),
            Vec::new()
        );
    }

    #[test]
    fn rounded_geometry_uses_scanlines_and_a_middle_rectangle() {
        let rects = rounded_rect_rects(area(0, 0, 100, 100), Corners::all(px(10.)));
        assert_eq!(rects.len(), 21);
        assert_eq!(rects[0], area(7, 0, 86, 1));
        assert_eq!(rects[9], area(0, 9, 100, 1));
        assert_eq!(rects[10], area(7, 99, 86, 1));
        assert_eq!(rects[20], area(0, 10, 100, 80));
    }

    #[test]
    fn radii_are_clamped_and_asymmetric_corners_are_independent() {
        let clamped = rounded_rect_rects(area(0, 0, 100, 100), Corners::all(px(200.)));
        assert_eq!(clamped.len(), 100);
        assert_eq!(clamped[0], area(43, 0, 14, 1));

        let radii = Corners {
            top_left: px(10.),
            ..Corners::default()
        };
        let rects = rounded_rect_rects(area(0, 0, 100, 100), radii);
        assert_eq!(rects.len(), 11);
        assert_eq!(rects[0], area(7, 0, 93, 1));
        assert_eq!(rects[10], area(0, 10, 100, 90));
    }

    #[test]
    fn resize_bands_are_added_only_on_untiled_edges() {
        let frame = area(20, 20, 200, 100);
        let floating = input_rects_for_frame(frame, Corners::default(), Tiling::default());
        assert_eq!(floating.len(), 5);
        assert_eq!(floating[1], area(16, 16, 208, 8));
        assert_eq!(floating[2], area(16, 116, 208, 8));
        assert_eq!(floating[3], area(16, 20, 8, 100));
        assert_eq!(floating[4], area(216, 20, 8, 100));

        let tiling = Tiling {
            top: true,
            left: true,
            ..Tiling::default()
        };
        let tiled = input_rects_for_frame(frame, Corners::default(), tiling);
        assert_eq!(tiled.len(), 3);
        assert_eq!(tiled[1], area(16, 116, 208, 8));
        assert_eq!(tiled[2], area(216, 20, 8, 100));

        let fully_tiled = input_rects_for_frame(frame, Corners::default(), Tiling::tiled());
        assert_eq!(fully_tiled, vec![frame]);
    }

    #[test]
    fn rounded_input_state_covers_tiling_maximize_fullscreen_server_and_restoration() {
        let floating = Decorations::Client {
            tiling: Tiling::default(),
        };
        let left_tiled = Decorations::Client {
            tiling: Tiling {
                left: true,
                ..Tiling::default()
            },
        };
        let fully_tiled = Decorations::Client {
            tiling: Tiling::tiled(),
        };

        assert!(!is_tiled(floating));
        assert!(uses_rounded_input(floating, false, false));
        assert!(is_tiled(left_tiled));
        assert!(!uses_rounded_input(left_tiled, false, false));
        assert!(is_tiled(fully_tiled));
        assert!(!uses_rounded_input(fully_tiled, false, false));
        assert!(!uses_rounded_input(floating, true, false));
        assert!(!uses_rounded_input(floating, false, true));
        assert!(!uses_rounded_input(Decorations::Server, false, false));

        // The existing Geometry key includes decorations and radii, so this
        // floating restoration is a new state and reinstalls rounded input.
        assert!(uses_rounded_input(floating, false, false));
    }

    #[test]
    fn control_width_includes_side_order_capabilities_and_insets() {
        let layout = WindowButtonLayout {
            left: [
                Some(WindowButton::Close),
                Some(WindowButton::Minimize),
                None,
            ],
            right: [
                Some(WindowButton::Maximize),
                Some(WindowButton::Close),
                None,
            ],
        };
        let controls = WindowControls {
            maximize: false,
            minimize: true,
            ..WindowControls::default()
        };
        assert_eq!(supported_window_button_counts(layout, controls), (2, 1));
        assert_eq!(window_controls_width_for_layout(layout, controls), 130.);
    }

    #[test]
    fn control_groups_use_horizontal_flex_for_reported_gnome_buttons() {
        for side in [WindowControlSide::Left, WindowControlSide::Right] {
            let mut group = window_control_group(side);
            assert_eq!(group.style().display, Some(gpui::Display::Flex));
            assert_eq!(group.style().flex_direction, Some(gpui::FlexDirection::Row));
        }

        let layout = WindowButtonLayout::parse("appmenu:minimize,close")
            .unwrap_or_else(|error| panic!("{error}"));
        let controls = WindowControls::default();
        assert_eq!(supported_window_button_counts(layout, controls), (0, 2));
        assert_eq!(window_controls_width_for_layout(layout, controls), 88.);
    }

    #[test]
    fn maximize_presentation_switches_to_restore() {
        let (icon, label) = window_control_presentation(WindowButton::Maximize, false);
        assert!(matches!(icon, IconName::WindowMaximize));
        assert_eq!(label, "Maximize");

        let (icon, label) = window_control_presentation(WindowButton::Maximize, true);
        assert!(matches!(icon, IconName::WindowRestore));
        assert_eq!(label, "Restore");
    }

    #[test]
    fn circular_faces_are_inset_from_rounded_outer_corners() {
        let centering_inset = (CONTROL_HIT_SIZE - CONTROL_VISUAL_SIZE) / 2.;
        assert!(CONTROL_VISUAL_SIZE < CONTROL_HIT_SIZE);
        assert!(CONTROL_TOP_INSET + centering_inset >= 10.);
        assert!(CONTROL_RIGHT_INSET + centering_inset >= 10.);
    }
}
