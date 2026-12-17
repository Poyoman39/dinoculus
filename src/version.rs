use std::env;

const ART: &str = include_str!(concat!(env!("OUT_DIR"), "/release_art.ans"));
const ART_WIDTH: usize = 48;
const GAP: usize = 2;
const TITLE: &str = "dinoculus";
const ACCENT: &str = "\x1b[1;38;2;57;211;83m";
const RESET: &str = "\x1b[0m";
const STRIP_COLORS: [(u8, u8, u8); 8] = [
    (0x0e, 0x44, 0x29),
    (0x00, 0x6d, 0x32),
    (0x26, 0xa6, 0x41),
    (0x39, 0xd3, 0x53),
    (0x9a, 0x2f, 0x4a),
    (0xe5, 0x48, 0x4d),
    (0xf2, 0x8a, 0x7e),
    (0xfc, 0xfc, 0xe6),
];

pub fn print_banner() {
    let fields = build_fields();
    let info_width = fields
        .iter()
        .map(|(key, value)| key.len() + 2 + value.chars().count())
        .max()
        .unwrap_or_default();
    let info = build_info(fields);
    let art: Vec<&str> = ART.lines().collect();
    let show_art = !art.is_empty()
        && get_terminal_width().is_some_and(|width| width >= ART_WIDTH + GAP + info_width);
    if !show_art {
        info.iter().for_each(|line| println!("{line}"));
        return;
    }
    let offset = art.len().saturating_sub(info.len()) / 2;
    let blank = " ".repeat(ART_WIDTH);
    (0..art.len().max(offset + info.len())).for_each(|index| {
        let left = art.get(index).copied().unwrap_or(&blank);
        let right = index.checked_sub(offset).and_then(|row| info.get(row));
        match right {
            Some(line) => println!("{left}{}{line}", " ".repeat(GAP)),
            None => println!("{left}"),
        }
    });
}

fn build_fields() -> Vec<(&'static str, String)> {
    let version = env!("CARGO_PKG_VERSION");
    let release = env!("DINOCULUS_RELEASE_NAME");
    let repository = env!("CARGO_PKG_REPOSITORY");
    let channel = if version.contains('-') {
        "pre-release"
    } else {
        "stable"
    };
    let binary = env::current_exe()
        .ok()
        .map(|path| to_home_relative(&path.to_string_lossy()));
    [
        Some(("Version", version.to_string())),
        (!release.is_empty()).then(|| ("Release", release.to_string())),
        Some(("Channel", channel.to_string())),
        binary.map(|path| ("Binary", path)),
        Some((
            "Repo",
            repository
                .strip_prefix("https://")
                .unwrap_or(repository)
                .to_string(),
        )),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn build_info(fields: Vec<(&str, String)>) -> Vec<String> {
    let strip: String = STRIP_COLORS
        .iter()
        .map(|(red, green, blue)| format!("\x1b[38;2;{red};{green};{blue}m███"))
        .collect();
    [
        format!("{ACCENT}{TITLE}{RESET}"),
        format!("{}{RESET}", "─".repeat(TITLE.len())),
    ]
    .into_iter()
    .chain(
        fields
            .into_iter()
            .map(|(key, value)| format!("{ACCENT}{key}:{RESET} {value}{RESET}")),
    )
    .chain([String::new(), format!("{strip}{RESET}")])
    .collect()
}

fn to_home_relative(path: &str) -> String {
    env::var("HOME")
        .ok()
        .filter(|home| !home.is_empty())
        .and_then(|home| path.strip_prefix(&home).map(|rest| format!("~{rest}")))
        .unwrap_or_else(|| path.to_string())
}

fn get_terminal_width() -> Option<usize> {
    let mut size = libc::winsize {
        ws_row: 0,
        ws_col: 0,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let status = unsafe { libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut size) };
    (status == 0 && size.ws_col > 0).then_some(usize::from(size.ws_col))
}
