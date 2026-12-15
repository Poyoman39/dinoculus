use std::borrow::Cow;

use gpui::{AssetSource, Result, SharedString};

pub const FOLDER_ICON: &str = "icons/folder.svg";
pub const FOLDER_OPEN_ICON: &str = "icons/folder-open.svg";
pub const SORT_ICON: &str = "file_icons/list-filter.svg";

const OWN_PREFIX: &str = "file_icons/";
const FALLBACK_ICON: (&str, u32) = ("icons/file.svg", 0x8B949E);

const OWN_ICONS: &[(&str, &[u8])] = &[
    (
        "file_icons/list-filter.svg",
        include_bytes!("../assets/file_icons/list-filter.svg"),
    ),
    (
        "file_icons/atom.svg",
        include_bytes!("../assets/file_icons/atom.svg"),
    ),
    (
        "file_icons/braces.svg",
        include_bytes!("../assets/file_icons/braces.svg"),
    ),
    (
        "file_icons/code.svg",
        include_bytes!("../assets/file_icons/code.svg"),
    ),
    (
        "file_icons/cog.svg",
        include_bytes!("../assets/file_icons/cog.svg"),
    ),
    (
        "file_icons/file-code.svg",
        include_bytes!("../assets/file_icons/file-code.svg"),
    ),
    (
        "file_icons/file-text.svg",
        include_bytes!("../assets/file_icons/file-text.svg"),
    ),
    (
        "file_icons/flask-conical.svg",
        include_bytes!("../assets/file_icons/flask-conical.svg"),
    ),
    (
        "file_icons/hash.svg",
        include_bytes!("../assets/file_icons/hash.svg"),
    ),
    (
        "file_icons/image.svg",
        include_bytes!("../assets/file_icons/image.svg"),
    ),
    (
        "file_icons/lock.svg",
        include_bytes!("../assets/file_icons/lock.svg"),
    ),
    (
        "file_icons/terminal.svg",
        include_bytes!("../assets/file_icons/terminal.svg"),
    ),
];

const NAME_MARKERS: &[(&str, &str, u32)] = &[
    (".test.", "file_icons/flask-conical.svg", 0x89A367),
    (".stories.", "icons/book-open.svg", 0xD17594),
];

const EXTENSION_ICONS: &[(&str, &str, u32)] = &[
    ("tsx", "file_icons/atom.svg", 0x6B90A0),
    ("jsx", "file_icons/atom.svg", 0x6B90A0),
    ("ts", "file_icons/file-code.svg", 0x567AA1),
    ("js", "file_icons/file-code.svg", 0xA59B5B),
    ("scss", "file_icons/hash.svg", 0xB48199),
    ("sass", "file_icons/hash.svg", 0xB48199),
    ("css", "file_icons/hash.svg", 0x6B90A0),
    ("html", "file_icons/code.svg", 0xB7825F),
    ("md", "file_icons/file-text.svg", 0x6B90A0),
    ("rs", "file_icons/cog.svg", 0xC8AB9A),
    ("json", "file_icons/braces.svg", 0xA59B5B),
    ("png", "file_icons/image.svg", 0x9E88B0),
    ("jpg", "file_icons/image.svg", 0x9E88B0),
    ("jpeg", "file_icons/image.svg", 0x9E88B0),
    ("gif", "file_icons/image.svg", 0x9E88B0),
    ("svg", "file_icons/image.svg", 0x9E88B0),
    ("lock", "file_icons/lock.svg", 0x8B949E),
    ("sh", "file_icons/terminal.svg", 0x5B8946),
    ("toml", "icons/settings.svg", 0x8B949E),
    ("yaml", "icons/settings.svg", 0x8B949E),
    ("yml", "icons/settings.svg", 0x8B949E),
];

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if path.starts_with(OWN_PREFIX) {
            return Ok(OWN_ICONS
                .iter()
                .find(|(own_path, _)| *own_path == path)
                .map(|(_, bytes)| Cow::Borrowed(*bytes)));
        }
        gpui_component_assets::Assets.load(path)
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let bundled = gpui_component_assets::Assets.list(path)?;
        Ok(bundled
            .into_iter()
            .chain(
                OWN_ICONS
                    .iter()
                    .filter(|(own_path, _)| own_path.starts_with(path))
                    .map(|(own_path, _)| SharedString::from(*own_path)),
            )
            .collect())
    }
}

pub fn get_file_icon(path: &str) -> (&'static str, u32) {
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
        .map_or(FALLBACK_ICON, |(_, icon, color)| (icon, *color))
}
