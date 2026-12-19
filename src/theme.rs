use gpui::{App, Global, WindowAppearance, px, rgb, rgba};
use gpui_component::{Theme, ThemeColor, ThemeMode};

use crate::highlight::Token;
use crate::load::Mode;

pub struct Palette {
    pub window: u32,
    pub card: u32,
    pub surface: u32,
    pub hover: u32,
    pub pill_selected: u32,
    pub pill_border: u32,
    pub pill_hover: u32,
    pub guide: u32,
    pub inset: u32,
    pub border: u32,
    pub border_muted: u32,
    pub text: u32,
    pub text_muted: u32,
    pub text_faint: u32,
    pub accent: u32,
    pub accent_subtle: u32,
    pub github_mark: u32,
    pub flag: u32,
    pub added_text: u32,
    pub removed_text: u32,
    pub violet_accent: u32,
    pub violet_tint: u32,
    pub green_tint: u32,
    pub button: u32,
    pub button_hover: u32,
    pub button_text: u32,
    pub button_divider: u32,
    pub added_line: u32,
    pub added_gutter: u32,
    pub removed_line: u32,
    pub removed_gutter: u32,
    pub added_word: u32,
    pub removed_word: u32,
    pub hunk_line: u32,
    pub line_hover: u32,
    pub flash_line: u32,
    pub search_match: u32,
    pub search_current: u32,
    pub search_line: u32,
    pub search_line_current: u32,
    pub scroll_thumb: u32,
    pub syntax_comment: u32,
    pub syntax_keyword: u32,
    pub syntax_string: u32,
    pub syntax_constant: u32,
    pub syntax_function: u32,
    pub syntax_type: u32,
    pub syntax_operator: u32,
}

const DARK: Palette = Palette {
    window: 0x1f1f22,
    card: 0x151517,
    surface: 0x1c1c1e,
    hover: 0x242428,
    pill_selected: 0x2f2f35,
    pill_border: 0x3a3a41,
    pill_hover: 0x29292d,
    guide: 0x2a2a2f,
    inset: 0x111113,
    border: 0x2c2c31,
    border_muted: 0x232327,
    text: 0xe4e4e7,
    text_muted: 0x8b8b92,
    text_faint: 0x5e5e66,
    accent: 0x6aa5f7,
    accent_subtle: 0x6aa5f72e,
    github_mark: 0xb48cf2,
    flag: 0xf59e0b,
    added_text: 0x5fbf73,
    removed_text: 0xe8746c,
    violet_accent: 0xa78bfa,
    violet_tint: 0xa78bfa29,
    green_tint: 0x5fbf7329,
    button: 0x2c2c2e,
    button_hover: 0x3a3a3c,
    button_text: 0xffffff,
    button_divider: 0x48484c,
    added_line: 0x2ea0431a,
    added_gutter: 0x2ea04314,
    removed_line: 0xe0504a1a,
    removed_gutter: 0xe0504a14,
    added_word: 0x2ea04366,
    removed_word: 0xe0504a66,
    hunk_line: 0xffffff08,
    line_hover: 0xffffff0a,
    flash_line: 0xd6a23a40,
    search_match: 0xd6a23a38,
    search_current: 0xf0b43c8c,
    search_line: 0xd6a23a14,
    search_line_current: 0xf0b43c24,
    scroll_thumb: 0xffffff38,
    syntax_comment: 0x74747e,
    syntax_keyword: 0xc4a0f2,
    syntax_string: 0xa8d394,
    syntax_constant: 0xe8a878,
    syntax_function: 0x82b8f2,
    syntax_type: 0xe6c88a,
    syntax_operator: 0x86cccc,
};

const LIGHT: Palette = Palette {
    window: 0xececee,
    card: 0xffffff,
    surface: 0xf5f5f7,
    hover: 0xebebef,
    pill_selected: 0xe0e0e6,
    pill_border: 0xc9c9d0,
    pill_hover: 0xe8e8ec,
    guide: 0xdedee3,
    inset: 0xf0f0f3,
    border: 0xd9d9de,
    border_muted: 0xe5e5ea,
    text: 0x1d1d1f,
    text_muted: 0x6e6e73,
    text_faint: 0x9a9aa0,
    accent: 0x2f6fde,
    accent_subtle: 0x2f6fde24,
    github_mark: 0x8250df,
    flag: 0xb45309,
    added_text: 0x1a7f37,
    removed_text: 0xcf222e,
    violet_accent: 0x7c5cd6,
    violet_tint: 0x7c5cd61f,
    green_tint: 0x1a7f371f,
    button: 0xe5e5ea,
    button_hover: 0xd8d8de,
    button_text: 0x1d1d1f,
    button_divider: 0xc7c7cc,
    added_line: 0x2da44e1c,
    added_gutter: 0x2da44e14,
    removed_line: 0xcf222e14,
    removed_gutter: 0xcf222e0e,
    added_word: 0x2da44e40,
    removed_word: 0xcf222e33,
    hunk_line: 0x0000000a,
    line_hover: 0x0000000a,
    flash_line: 0xd6a23a40,
    search_match: 0xf5c2304d,
    search_current: 0xf0a8209e,
    search_line: 0xf5c23014,
    search_line_current: 0xf0a82024,
    scroll_thumb: 0x00000040,
    syntax_comment: 0x8a8a92,
    syntax_keyword: 0x8239c9,
    syntax_string: 0x22863a,
    syntax_constant: 0xb35900,
    syntax_function: 0x0b5fc9,
    syntax_type: 0x9a6700,
    syntax_operator: 0x1b7c83,
};

pub const TRANSPARENT: u32 = 0x00000000;
pub const RESOLVED_OPACITY: f32 = 0.55;
pub const CARD_RADIUS: f32 = 10.;
pub const GAP: f32 = 8.;
pub const TITLEBAR_HEIGHT: f32 = 38.;
pub const TRAFFIC_LIGHTS_WIDTH: f32 = 79.;

pub const MONO_FONT: &str = "Menlo";
pub const CODE_SIZE: f32 = 12.;
pub const CHEVRON_SIZE: f32 = 15.;
pub const VIEWED_OPACITY: f32 = 0.5;

struct ActivePalette(&'static Palette);

impl Global for ActivePalette {}

impl Palette {
    pub fn get_token_color(&self, token: Token) -> u32 {
        match token {
            Token::Comment => self.syntax_comment,
            Token::Keyword => self.syntax_keyword,
            Token::String => self.syntax_string,
            Token::Constant => self.syntax_constant,
            Token::Function => self.syntax_function,
            Token::Type => self.syntax_type,
            Token::Operator => self.syntax_operator,
        }
    }
}

pub fn apply_appearance(appearance: WindowAppearance, cx: &mut App) {
    let palette = match appearance {
        WindowAppearance::Light | WindowAppearance::VibrantLight => &LIGHT,
        WindowAppearance::Dark | WindowAppearance::VibrantDark => &DARK,
    };
    cx.set_global(ActivePalette(palette));
    // Changing mode loads the registered theme over the current colors. Apply
    // our palette in a second update so no stock chrome color is left behind.
    Theme::change(ThemeMode::from(appearance), None, cx);
    apply_component_theme(palette, cx);
}

fn apply_component_theme(palette: &Palette, cx: &mut App) {
    let mode = Theme::global(cx).mode;
    Theme::update(cx, |theme| {
        theme.colors = component_theme_colors(palette, mode);
        theme.transparent = rgba(TRANSPARENT).into();
        theme.shadow = false;
        theme.window_radius = px(10.);
    });
}

fn component_theme_colors(palette: &Palette, mode: ThemeMode) -> ThemeColor {
    let mut colors = match mode {
        ThemeMode::Dark => *ThemeColor::dark(),
        ThemeMode::Light => *ThemeColor::light(),
    };
    colors.background = rgb(palette.inset).into();
    colors.foreground = rgb(palette.text).into();
    colors.border = rgb(palette.border).into();
    colors.input = rgb(palette.border).into();
    colors.ring = rgb(palette.accent).into();
    colors.accent = rgb(palette.accent).into();
    colors.accent_foreground = rgb(palette.text).into();
    colors.primary = rgb(palette.accent).into();
    colors.muted = rgb(palette.surface).into();
    colors.muted_foreground = rgb(palette.text_muted).into();
    colors.secondary = rgb(palette.surface).into();
    colors.secondary_foreground = rgb(palette.text).into();
    colors.secondary_hover = rgb(palette.button_hover).into();
    colors.secondary_active = rgb(palette.pill_selected).into();
    colors.danger = rgb(palette.removed_text).into();
    colors.danger_hover = rgb(palette.removed_text).into();
    colors.danger_active = rgb(palette.removed_text).into();
    colors.danger_foreground = rgb(0xffffff).into();
    colors.button = rgb(palette.button).into();
    colors.button_hover = rgb(palette.button_hover).into();
    colors.button_active = rgb(palette.pill_selected).into();
    colors.button_foreground = rgb(palette.button_text).into();
    colors.title_bar = rgb(palette.window).into();
    colors.title_bar_border = rgb(palette.border_muted).into();
    colors.window_border = rgb(palette.border_muted).into();
    colors.overlay = rgba(0x00000066).into();
    colors.switch = rgb(palette.button_divider).into();
    colors.switch_thumb = rgb(0xffffff).into();
    colors.caret = rgb(palette.accent).into();
    colors.selection = rgba(palette.accent_subtle).into();
    colors
}

pub fn get_palette(cx: &App) -> &'static Palette {
    cx.global::<ActivePalette>().0
}

pub struct ModeColors {
    pub accent: u32,
    pub tint: u32,
}

impl Mode {
    pub fn get_mode_colors(&self, palette: &Palette) -> ModeColors {
        match self.accent.as_str() {
            "green" => ModeColors {
                accent: palette.added_text,
                tint: palette.green_tint,
            },
            _ => ModeColors {
                accent: palette.violet_accent,
                tint: palette.violet_tint,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_chrome_colors(palette: &Palette, mode: ThemeMode) {
        let colors = component_theme_colors(palette, mode);
        for (actual, expected) in [
            (colors.title_bar, rgb(palette.window).into()),
            (colors.title_bar_border, rgb(palette.border_muted).into()),
            (colors.window_border, rgb(palette.border_muted).into()),
            (colors.background, rgb(palette.inset).into()),
            (colors.foreground, rgb(palette.text).into()),
            (colors.muted, rgb(palette.surface).into()),
            (colors.muted_foreground, rgb(palette.text_muted).into()),
            (colors.secondary, rgb(palette.surface).into()),
            (colors.secondary_foreground, rgb(palette.text).into()),
            (colors.secondary_hover, rgb(palette.button_hover).into()),
            (colors.secondary_active, rgb(palette.pill_selected).into()),
            (colors.danger, rgb(palette.removed_text).into()),
            (colors.danger_hover, rgb(palette.removed_text).into()),
            (colors.danger_active, rgb(palette.removed_text).into()),
            (colors.button, rgb(palette.button).into()),
            (colors.button_hover, rgb(palette.button_hover).into()),
            (colors.button_active, rgb(palette.pill_selected).into()),
            (colors.button_foreground, rgb(palette.button_text).into()),
            (colors.accent, rgb(palette.accent).into()),
            (colors.accent_foreground, rgb(palette.text).into()),
            (colors.primary, rgb(palette.accent).into()),
            (colors.border, rgb(palette.border).into()),
            (colors.input, rgb(palette.border).into()),
            (colors.ring, rgb(palette.accent).into()),
            (colors.switch, rgb(palette.button_divider).into()),
            (colors.switch_thumb, rgb(0xffffff).into()),
            (colors.caret, rgb(palette.accent).into()),
            (colors.selection, rgba(palette.accent_subtle).into()),
        ] {
            assert_eq!(actual, expected);
        }
        assert_eq!(colors.danger_foreground, rgb(0xffffff).into());
        assert_eq!(colors.overlay, rgba(0x00000066).into());

        let defaults = match mode {
            ThemeMode::Dark => ThemeColor::dark(),
            ThemeMode::Light => ThemeColor::light(),
        };
        assert_eq!(colors.popover, defaults.popover);
        assert_eq!(colors.popover_foreground, defaults.popover_foreground);
    }

    #[test]
    fn dark_and_light_chrome_colors_keep_mode_defaults_and_dinoculus_palette() {
        assert_chrome_colors(&DARK, ThemeMode::Dark);
        assert_chrome_colors(&LIGHT, ThemeMode::Light);
        assert_ne!(
            component_theme_colors(&DARK, ThemeMode::Dark).title_bar,
            component_theme_colors(&LIGHT, ThemeMode::Light).title_bar
        );
    }
}
