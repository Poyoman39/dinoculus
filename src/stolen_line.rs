mod scenes;

use std::collections::BTreeSet;
use std::ops::Range;
use std::sync::LazyLock;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use cpui::{Bitmap, Ui};

use crate::spinner::rasterize_frame;
use crate::theme::{self, Palette};
use scenes::SCENES;

const SCENE_COUNT: usize = 20;
const CYCLE: Duration = Duration::from_secs(10 * SCENE_COUNT as u64);
const STEPS_PER_SCENE: f32 = 40.;
const STRIP_WIDTH: f32 = 360.;
const STRIP_HEIGHT: f32 = 48.;
const SPRITE_SIDE: f32 = 34.;
const SPRITE_CELLS: usize = 17;
const CHIP_WIDTH: f32 = 144.;
const CHIP_REST_LEFT: f32 = (STRIP_WIDTH - CHIP_WIDTH) / 2.;
const LABEL_WIDTH: f32 = 160.;
const STRIP_MARGIN_TOP: f32 = 16.;
const STRIP_TEXT_SIZE: f32 = 12.;
const STRIP_LINE_HEIGHT: f32 = 19.;
const EDGE_FADE: f32 = 48.;
const RASTER_SCALE: f32 = 2.;
const PISTACHE_COLOR: &str = "#6fcfae";
const ECLIPS_COLOR: &str = "#e08aa8";
const BLANK_ROW: &str = ".................";

const RESTING_CODES: [&str; 3] = ["fn review()", "let eye = open();", "fn diff(a, b)"];

type Frames = LazyLock<Vec<Bitmap>>;

#[derive(Clone, Copy)]
enum Character {
    Eclips,
    Pistache,
}

struct Hop {
    during: Range<f32>,
    height: f32,
}

struct Pose {
    during: Range<f32>,
    frames: &'static Frames,
}

struct Walk {
    path: &'static [(f32, f32)],
    faces_left: Range<f32>,
    hops: &'static [Hop],
    poses: &'static [Pose],
}

struct Carry {
    by: Character,
    during: Range<f32>,
    landing: f32,
    hold: (f32, f32),
}

struct Rewrite {
    during: Range<f32>,
    text: &'static str,
}

struct Chip {
    code: Option<&'static str>,
    rest_top: f32,
    carries: &'static [Carry],
    stolen: Range<f32>,
    rewrites: &'static [Rewrite],
    shown: Range<f32>,
}

struct Label {
    text: &'static str,
    by: Character,
    top: f32,
    shown: Range<f32>,
}

struct Scene {
    eclips: Walk,
    pistache: Walk,
    chips: &'static [Chip],
    labels: &'static [Label],
}

impl Scene {
    fn get_walk(&self, character: Character) -> &Walk {
        match character {
            Character::Eclips => &self.eclips,
            Character::Pistache => &self.pistache,
        }
    }
}

const PISTACHE_BODY: [&str; 12] = [
    ".........######..",
    "........#########",
    "........###o#####",
    "........#######.#",
    "........#####....",
    "........######.#.",
    "........########.",
    ".........#####...",
    "....############.",
    "..##############.",
    ".######...###.#..",
    "##..###...###..#.",
];
const PISTACHE_LEGS: [[&str; 4]; 2] = [
    [
        "#....##....##....",
        ".....##....###...",
        ".....##.....###..",
        "....###......##..",
    ],
    [
        "#.....##..##.....",
        "......##..##.....",
        ".....##....##....",
        "....###....###...",
    ],
];
const PISTACHE_CHOMP: [&str; 16] = [
    ".........######..",
    "........#########",
    "........###o#####",
    "........#######..",
    "........####.....",
    "........###......",
    "........####.#.#.",
    ".........#######.",
    "....############.",
    "..##############.",
    ".######...###.#..",
    "##..###...###..#.",
    "#....##....##....",
    ".....##....###...",
    ".....##.....###..",
    "....###......##..",
];
const PISTACHE_SLEEP: [&str; 6] = [
    "...........#####.",
    "....######.##o###",
    "..###########.###",
    ".###############.",
    "##.#############.",
    "#..##..##...####.",
];
const ECLIPS_BODY: [&str; 11] = [
    "............#...#",
    "............##.##",
    "............#####",
    "..##........##c##",
    ".#..........###o#",
    ".#..........#####",
    "..#..........###.",
    "...#........####.",
    "....###########..",
    "....###########..",
    "....##########...",
];
const ECLIPS_LEGS: [[&str; 5]; 2] = [
    [
        "....#.#.....#.#..",
        "....#.#.....#.#..",
        "....#.#.....#.#..",
        "....#.#.....#.#..",
        "...##.##...##.##.",
    ],
    [
        "....#.#.....#.#..",
        "...#...#...#...#.",
        "...#...#...#...#.",
        "..#.....#.#.....#",
        ".##.....##.....##",
    ],
];

static PISTACHE_FRAMES: Frames = LazyLock::new(|| {
    build_sprite_frames(
        PISTACHE_LEGS.map(|legs| PISTACHE_BODY.iter().chain(legs.iter()).copied().collect()),
        PISTACHE_COLOR,
    )
});
static CHOMP_FRAMES: Frames = LazyLock::new(|| {
    let closed = PISTACHE_BODY
        .iter()
        .chain(PISTACHE_LEGS[0].iter())
        .copied()
        .collect();
    build_sprite_frames([PISTACHE_CHOMP.to_vec(), closed], PISTACHE_COLOR)
});
static SLEEP_FRAMES: Frames = LazyLock::new(|| {
    let rows: Vec<&str> = std::iter::repeat_n(BLANK_ROW, 10)
        .chain(PISTACHE_SLEEP.iter().copied())
        .collect();
    build_sprite_frames([rows.clone(), rows], PISTACHE_COLOR)
});
static ECLIPS_FRAMES: Frames = LazyLock::new(|| {
    build_sprite_frames(
        ECLIPS_LEGS.map(|legs| ECLIPS_BODY.iter().chain(legs.iter()).copied().collect()),
        ECLIPS_COLOR,
    )
});

#[derive(Clone, Copy)]
pub struct StolenLine {
    order: [usize; SCENE_COUNT],
    resting_code: &'static str,
}

impl StolenLine {
    pub fn pick() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |elapsed| u64::from(elapsed.subsec_nanos()));
        let shuffled: Vec<usize> = (0..SCENE_COUNT)
            .map(|index| (get_shuffle_key(seed, index), index))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(|(_, index)| index)
            .collect();
        Self {
            order: std::array::from_fn(|position| shuffled[position]),
            resting_code: RESTING_CODES[seed as usize % RESTING_CODES.len()],
        }
    }
}

fn get_shuffle_key(seed: u64, index: usize) -> u64 {
    let mixed = seed.wrapping_add((index as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15));
    let mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    let mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    mixed ^ (mixed >> 31)
}

fn build_sprite_frames(poses: [Vec<&str>; 2], color: &str) -> Vec<Bitmap> {
    let raster = (SPRITE_SIDE * RASTER_SCALE) as u32;
    [false, true]
        .iter()
        .flat_map(|&mirrored| poses.iter().map(move |rows| (rows, mirrored)))
        .map(|(rows, mirrored)| {
            rasterize_frame(&build_sprite_svg(rows, color, mirrored, raster), raster)
        })
        .collect::<Option<_>>()
        .unwrap_or_default()
}

fn build_sprite_svg(rows: &[&str], color: &str, mirrored: bool, raster: u32) -> String {
    let pixels: String = rows
        .iter()
        .enumerate()
        .flat_map(|(y, row)| {
            row.chars()
                .enumerate()
                .filter(|(_, cell)| *cell != '.')
                .map(move |(x, cell)| {
                    let fill = if cell == '#' { color } else { "#1a182e" };
                    format!(r#"<rect x="{x}" y="{y}" width="1" height="1" fill="{fill}"/>"#)
                })
        })
        .collect();
    let transform = if mirrored {
        format!("translate({SPRITE_CELLS} 0) scale(-1 1)")
    } else {
        String::new()
    };
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{raster}" height="{raster}" viewBox="0 0 {SPRITE_CELLS} {SPRITE_CELLS}" shape-rendering="crispEdges"><g transform="{transform}" opacity="0.85">{pixels}</g></svg>"#
    )
}

fn get_path_position(path: &[(f32, f32)], delta: f32) -> f32 {
    path.windows(2)
        .enumerate()
        .find(|(_, pair)| delta <= pair[1].0)
        .map_or(path[path.len() - 1].1, |(index, pair)| {
            let (start, from) = pair[0];
            let (end, to) = pair[1];
            let standing_before = index > 0 && path[index - 1].1 == from;
            let standing_after = path.get(index + 2).is_some_and(|next| next.1 == to);
            let start_speed = if standing_before { 0. } else { 1. };
            let end_speed = if standing_after { 0. } else { 1. };
            from + (to - from) * get_eased((delta - start) / (end - start), start_speed, end_speed)
        })
}

fn get_eased(linear: f32, start_speed: f32, end_speed: f32) -> f32 {
    let squared = linear * linear;
    let cubed = squared * linear;
    3. * squared - 2. * cubed
        + (cubed - 2. * squared + linear) * start_speed
        + (cubed - squared) * end_speed
}

fn get_hop_height(hops: &[Hop], delta: f32) -> f32 {
    hops.iter()
        .find(|hop| hop.during.contains(&delta))
        .map_or(0., |hop| {
            let progress = (delta - hop.during.start) / (hop.during.end - hop.during.start);
            hop.height * 4. * progress * (1. - progress)
        })
}

fn get_edge_opacity(left: f32, width: f32) -> f32 {
    (left.min(STRIP_WIDTH - left - width) / EDGE_FADE).clamp(0., 1.)
}

fn get_eased_lerp(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * get_eased(progress.clamp(0., 1.), 0., 0.)
}

fn get_chip_origin(chip: &Chip, scene: &Scene, delta: f32) -> (f32, f32) {
    chip.carries
        .iter()
        .find(|carry| (carry.during.start..carry.landing).contains(&delta))
        .map_or((CHIP_REST_LEFT, chip.rest_top), |carry| {
            let path = scene.get_walk(carry.by).path;
            let held_left = |at: f32| get_path_position(path, at) + carry.hold.0;
            if carry.during.contains(&delta) {
                (held_left(delta), carry.hold.1)
            } else {
                let progress = (delta - carry.during.end) / (carry.landing - carry.during.end);
                (
                    get_eased_lerp(held_left(carry.during.end), CHIP_REST_LEFT, progress),
                    get_eased_lerp(carry.hold.1, chip.rest_top, progress),
                )
            }
        })
}

fn show_sprite(ui: &mut Ui<'_>, frames: &'static Frames, walk: &Walk, delta: f32) {
    let left = get_path_position(walk.path, delta);
    let walking =
        (get_path_position(walk.path, (delta + 0.001).min(1.)) - left).abs() > f32::EPSILON;
    let pose = walk.poses.iter().find(|pose| pose.during.contains(&delta));
    let animated = walking || pose.is_some();
    let step = usize::from(animated) * ((delta * STEPS_PER_SCENE) as usize % 2);
    let mirrored = walk.faces_left.contains(&delta);
    let top = STRIP_HEIGHT - SPRITE_SIDE - get_hop_height(walk.hops, delta);
    let frame = pose
        .map_or(frames, |pose| pose.frames)
        .get(usize::from(mirrored) * 2 + step);
    ui.row()
        .absolute()
        .left(left)
        .top(top)
        .opacity(get_edge_opacity(left, SPRITE_SIDE))
        .children(|ui| {
            if let Some(frame) = frame {
                ui.image(frame).size(SPRITE_SIDE, SPRITE_SIDE);
            }
        });
}

fn show_chip(
    ui: &mut Ui<'_>,
    chip: &Chip,
    scene: &Scene,
    resting_code: &str,
    palette: &Palette,
    delta: f32,
) {
    let (left, top) = get_chip_origin(chip, scene, delta);
    let (background, text, sign) = if chip.stolen.contains(&delta) {
        (palette.removed_line, palette.removed_text, "\u{2212}")
    } else {
        (palette.added_line, palette.added_text, "+")
    };
    let rewrite = chip
        .rewrites
        .iter()
        .find(|rewrite| rewrite.during.contains(&delta));
    ui.row()
        .absolute()
        .left(left)
        .top(top)
        .w(CHIP_WIDTH)
        .opacity(get_edge_opacity(left, CHIP_WIDTH))
        .justify_center()
        .rounded_sm()
        .bg(theme::rgba(background))
        .text_color(theme::rgb(text))
        .mono()
        .children(|ui| match rewrite {
            Some(rewrite) => {
                ui.text(rewrite.text);
            }
            None => {
                ui.text(format_args!("{sign} {}", chip.code.unwrap_or(resting_code)));
            }
        });
}

fn show_label(ui: &mut Ui<'_>, label: &Label, scene: &Scene, delta: f32) {
    let center = get_path_position(scene.get_walk(label.by).path, delta) + SPRITE_SIDE / 2.;
    ui.row()
        .absolute()
        .left((center - LABEL_WIDTH / 2.).clamp(0., STRIP_WIDTH - LABEL_WIDTH))
        .top(label.top)
        .w(LABEL_WIDTH)
        .justify_center()
        .muted()
        .children(|ui| {
            ui.text(label.text);
        });
}

pub fn show_stolen_line(ui: &mut Ui<'_>, line: StolenLine) {
    let palette = theme::get_palette(ui);
    let position = (ui.elapsed().as_secs_f32() / CYCLE.as_secs_f32()).fract() * SCENE_COUNT as f32;
    let scene = &SCENES[line.order[position as usize % SCENE_COUNT]];
    let delta = position.fract();
    ui.stack()
        .size(STRIP_WIDTH, STRIP_HEIGHT)
        .mt(STRIP_MARGIN_TOP)
        .overflow_hidden()
        .text_size(STRIP_TEXT_SIZE)
        .line_height(STRIP_LINE_HEIGHT)
        .children(|ui| {
            for chip in scene
                .chips
                .iter()
                .filter(|chip| chip.shown.contains(&delta))
            {
                show_chip(ui, chip, scene, line.resting_code, palette, delta);
            }
            show_sprite(ui, &ECLIPS_FRAMES, &scene.eclips, delta);
            show_sprite(ui, &PISTACHE_FRAMES, &scene.pistache, delta);
            for label in scene
                .labels
                .iter()
                .filter(|label| label.shown.contains(&delta))
            {
                show_label(ui, label, scene, delta);
            }
        });
    ui.request_repaint();
}
