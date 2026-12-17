use std::sync::{Arc, LazyLock};
use std::time::Duration;

use gpui::{
    Animation, AnimationExt, ElementId, IntoElement, RenderImage, div, img, prelude::*, px,
};
use image::{Frame, ImageBuffer};
use resvg::{tiny_skia, usvg};

const CYCLE: Duration = Duration::from_millis(2600);
const FRAME_COUNT: usize = 156;
const RASTER_SCALE: f32 = 2.;
const PUPIL_KEYFRAMES: [(f32, f32); 6] = [
    (0., -12.),
    (0.1, -12.),
    (0.45, 12.),
    (0.55, 12.),
    (0.9, -12.),
    (1., -12.),
];

static SMALL_FRAMES: LazyLock<Vec<Arc<RenderImage>>> =
    LazyLock::new(|| build_frames(SpinnerSize::Small));
static LARGE_FRAMES: LazyLock<Vec<Arc<RenderImage>>> =
    LazyLock::new(|| build_frames(SpinnerSize::Large));

#[derive(Clone, Copy)]
pub enum SpinnerSize {
    Small,
    Large,
}

impl SpinnerSize {
    fn get_display_pixels(self) -> f32 {
        match self {
            Self::Small => 14.,
            Self::Large => 48.,
        }
    }

    fn get_frames(self) -> &'static [Arc<RenderImage>] {
        match self {
            Self::Small => &SMALL_FRAMES,
            Self::Large => &LARGE_FRAMES,
        }
    }
}

fn build_frames(size: SpinnerSize) -> Vec<Arc<RenderImage>> {
    let raster = (size.get_display_pixels() * RASTER_SCALE) as u32;
    (0..FRAME_COUNT)
        .map(|index| get_pupil_offset(index as f32 / FRAME_COUNT as f32))
        .map(|offset| rasterize_frame(&build_frame_svg(offset, raster), raster))
        .collect::<Option<_>>()
        .unwrap_or_default()
}

fn get_pupil_offset(progress: f32) -> f32 {
    PUPIL_KEYFRAMES
        .windows(2)
        .find(|pair| progress <= pair[1].0)
        .map_or(PUPIL_KEYFRAMES[0].1, |pair| {
            let (start, from) = pair[0];
            let (end, to) = pair[1];
            let linear = (progress - start) / (end - start);
            let eased = linear * linear * (3. - 2. * linear);
            from + (to - from) * eased
        })
}

pub(crate) fn rasterize_frame(svg: &str, raster: u32) -> Option<Arc<RenderImage>> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = tiny_skia::Pixmap::new(raster, raster)?;
    resvg::render(&tree, tiny_skia::Transform::default(), &mut pixmap.as_mut());
    let bgra = pixmap
        .pixels()
        .iter()
        .map(|pixel| pixel.demultiply())
        .flat_map(|color| [color.blue(), color.green(), color.red(), color.alpha()])
        .collect();
    let buffer = ImageBuffer::from_raw(raster, raster, bgra)?;
    Some(Arc::new(RenderImage::new(vec![Frame::new(buffer)])))
}

fn build_frame_svg(offset: f32, raster: u32) -> String {
    format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" width="{raster}" height="{raster}" viewBox="0 0 48 48"><defs><linearGradient id="og" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#7c4dff"/><stop offset="1" stop-color="#4f7bff"/></linearGradient><linearGradient id="wg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#ff8a3d"/><stop offset=".35" stop-color="#ff4d7a"/><stop offset=".7" stop-color="#d846ef"/><stop offset="1" stop-color="#8b5cf6"/></linearGradient><linearGradient id="cg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#6ee7b7"/><stop offset=".35" stop-color="#22c1c3"/><stop offset=".7" stop-color="#3b82f6"/><stop offset="1" stop-color="#a855f7"/></linearGradient><clipPath id="eyeclip"><path d="M4.16 22.2Q24 6.81 43.84 22.2Q46.16 24 43.84 25.8Q24 41.19 4.16 25.8Q1.84 24 4.16 22.2Z"/></clipPath><clipPath id="irisclip"><circle cx="24" cy="24" r="11"/></clipPath></defs><path d="M4.16 22.2Q24 6.81 43.84 22.2Q46.16 24 43.84 25.8Q24 41.19 4.16 25.8Q1.84 24 4.16 22.2Z" fill="#ffe07a"/><g clip-path="url(#eyeclip)"><g clip-path="url(#irisclip)"><rect x="8" y="13" width="32" height="22" fill="url(#wg)"/><g transform="translate({offset} 0)"><rect x="-10" y="13" width="34" height="22" fill="url(#cg)"/><path d="M24 13Q27.5 24 24 35Q20.5 24 24 13Z" fill="#2b1463"/></g></g><circle cx="19.5" cy="18.5" r="2.2" fill="#fff6f0"/></g><path d="M4.16 22.2Q24 6.81 43.84 22.2Q46.16 24 43.84 25.8Q24 41.19 4.16 25.8Q1.84 24 4.16 22.2Z" fill="none" stroke="url(#og)" stroke-width="1.5" stroke-linejoin="round"/></svg>"##
    )
}

pub fn render_spinner(id: impl Into<ElementId>, size: SpinnerSize) -> impl IntoElement {
    let side = px(size.get_display_pixels());
    let frames = size.get_frames();
    div().flex_none().size(side).with_animation(
        id,
        Animation::new(CYCLE).repeat(),
        move |spinner, delta| {
            let frame = frames.get((delta * FRAME_COUNT as f32) as usize % FRAME_COUNT);
            spinner.children(frame.map(|frame| img(frame.clone()).size(side)))
        },
    )
}
