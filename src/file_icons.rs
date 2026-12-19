use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};

use cpui::{Bitmap, IconName, Ui};
use resvg::{tiny_skia, usvg};

use crate::theme::rgb;

#[derive(Clone, Copy)]
pub struct OwnIcon {
    name: &'static str,
    svg: &'static str,
}

#[derive(Clone, Copy)]
pub enum FileIcon {
    Named(IconName),
    Own(OwnIcon),
}

pub const SORT_ICON: OwnIcon = OwnIcon {
    name: "list-filter",
    svg: include_str!("../assets/file_icons/list-filter.svg"),
};

const FILE_ICON_SIZE: f32 = 13.;

const ATOM: FileIcon = FileIcon::Own(OwnIcon {
    name: "atom",
    svg: include_str!("../assets/file_icons/atom.svg"),
});
const BOOK_OPEN: FileIcon = FileIcon::Own(OwnIcon {
    name: "book-open",
    svg: include_str!("../assets/file_icons/book-open.svg"),
});
const BRACES: FileIcon = FileIcon::Own(OwnIcon {
    name: "braces",
    svg: include_str!("../assets/file_icons/braces.svg"),
});
const CODE: FileIcon = FileIcon::Own(OwnIcon {
    name: "code",
    svg: include_str!("../assets/file_icons/code.svg"),
});
const COG: FileIcon = FileIcon::Own(OwnIcon {
    name: "cog",
    svg: include_str!("../assets/file_icons/cog.svg"),
});
const FILE_CODE: FileIcon = FileIcon::Own(OwnIcon {
    name: "file-code",
    svg: include_str!("../assets/file_icons/file-code.svg"),
});
const FILE_TEXT: FileIcon = FileIcon::Own(OwnIcon {
    name: "file-text",
    svg: include_str!("../assets/file_icons/file-text.svg"),
});
const FLASK_CONICAL: FileIcon = FileIcon::Own(OwnIcon {
    name: "flask-conical",
    svg: include_str!("../assets/file_icons/flask-conical.svg"),
});
const HASH: FileIcon = FileIcon::Own(OwnIcon {
    name: "hash",
    svg: include_str!("../assets/file_icons/hash.svg"),
});
const IMAGE: FileIcon = FileIcon::Own(OwnIcon {
    name: "image",
    svg: include_str!("../assets/file_icons/image.svg"),
});
const LOCK: FileIcon = FileIcon::Own(OwnIcon {
    name: "lock",
    svg: include_str!("../assets/file_icons/lock.svg"),
});
const TERMINAL: FileIcon = FileIcon::Own(OwnIcon {
    name: "terminal",
    svg: include_str!("../assets/file_icons/terminal.svg"),
});
const SETTINGS: FileIcon = FileIcon::Named(IconName::Settings);

const FALLBACK_ICON: (FileIcon, u32) = (FileIcon::Named(IconName::File), 0x8B949E);

const NAME_MARKERS: &[(&str, FileIcon, u32)] = &[
    (".test.", FLASK_CONICAL, 0x89A367),
    (".stories.", BOOK_OPEN, 0xD17594),
];

const EXTENSION_ICONS: &[(&str, FileIcon, u32)] = &[
    ("tsx", ATOM, 0x6B90A0),
    ("jsx", ATOM, 0x6B90A0),
    ("ts", FILE_CODE, 0x567AA1),
    ("js", FILE_CODE, 0xA59B5B),
    ("scss", HASH, 0xB48199),
    ("sass", HASH, 0xB48199),
    ("css", HASH, 0x6B90A0),
    ("html", CODE, 0xB7825F),
    ("md", FILE_TEXT, 0x6B90A0),
    ("rs", COG, 0xC8AB9A),
    ("json", BRACES, 0xA59B5B),
    ("png", IMAGE, 0x9E88B0),
    ("jpg", IMAGE, 0x9E88B0),
    ("jpeg", IMAGE, 0x9E88B0),
    ("gif", IMAGE, 0x9E88B0),
    ("svg", IMAGE, 0x9E88B0),
    ("lock", LOCK, 0x8B949E),
    ("sh", TERMINAL, 0x5B8946),
    ("toml", SETTINGS, 0x8B949E),
    ("yaml", SETTINGS, 0x8B949E),
    ("yml", SETTINGS, 0x8B949E),
];

type RasterKey = (&'static str, u32, u32);

static RASTERS: LazyLock<Mutex<HashMap<RasterKey, Option<Bitmap>>>> = LazyLock::new(Mutex::default);

pub fn show_file_icon(ui: &mut Ui<'_>, path: &str) {
    let (icon, color) = get_file_icon(path);
    match icon {
        FileIcon::Named(name) => {
            ui.icon(name).size(FILE_ICON_SIZE).text_color(rgb(color));
        }
        FileIcon::Own(own) => {
            if let Some(bitmap) = get_own_bitmap(ui, own, FILE_ICON_SIZE, color) {
                ui.image(&bitmap).size(FILE_ICON_SIZE, FILE_ICON_SIZE);
            }
        }
    }
}

pub fn get_own_bitmap(ui: &Ui<'_>, icon: OwnIcon, size: f32, color: u32) -> Option<Bitmap> {
    let raster = (size * ui.scale_factor()).ceil() as u32;
    RASTERS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .entry((icon.name, color, raster))
        .or_insert_with(|| rasterize_icon(icon.svg, color, raster))
        .clone()
}

fn rasterize_icon(svg: &str, color: u32, raster: u32) -> Option<Bitmap> {
    let colored = svg.replace("currentColor", &format!("#{color:06x}"));
    let tree = usvg::Tree::from_str(&colored, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(raster, raster)?;
    let scale = raster as f32 / tree.size().width();
    resvg::render(
        &tree,
        tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let rgba: Vec<u8> = pixmap
        .pixels()
        .iter()
        .map(|pixel| pixel.demultiply())
        .flat_map(|pixel| [pixel.red(), pixel.green(), pixel.blue(), pixel.alpha()])
        .collect();
    Bitmap::from_rgba(raster, raster, rgba)
}

fn get_file_icon(path: &str) -> (FileIcon, u32) {
    let name = path.rsplit('/').next().unwrap_or(path);
    NAME_MARKERS
        .iter()
        .find(|(marker, _, _)| name.contains(marker))
        .or_else(|| {
            name.rsplit_once('.').and_then(|(_, extension)| {
                EXTENSION_ICONS
                    .iter()
                    .find(|(known, _, _)| *known == extension)
            })
        })
        .map_or(FALLBACK_ICON, |(_, icon, color)| (*icon, *color))
}
