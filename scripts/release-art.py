import random
import sys
from pathlib import Path

from PIL import Image, ImageColor, ImageDraw, ImageFilter

GRID = 96
SIZE = 1024
GAP_COLOR = "#0d1117"
EMPTY_TILE = "#161b22"
BACKGROUND = ["#21144a", "#3a2a78", "#150c33"]
PALETTE = {
    **{color: color for color in BACKGROUND},
    "#6deeb1": "#26a641",
    "#a8f7d3": "#39d353",
    "#3a9a86": "#006d32",
    **{color: color for color in ["#39d353", "#26a641", "#006d32"]},
    **{color: color for color in ["#e5484d", "#f28a7e", "#9a2f4a", "#fcfce6", "#04020e"]},
}


def quantize(raw):
    palette = Image.new("P", (1, 1))
    palette.putpalette([channel for color in PALETTE for channel in ImageColor.getrgb(color)])
    return raw.convert("RGB").resize((GRID, GRID), Image.BOX).quantize(palette=palette, dither=Image.Dither.NONE)


def find_background(quantized):
    background_indexes = {list(PALETTE).index(color) for color in BACKGROUND}
    mask = Image.new("L", (GRID + 2, GRID + 2), 255)
    mask.paste(quantized.point([255 * (index in background_indexes) for index in range(256)], "L"), (1, 1))
    ImageDraw.floodfill(mask, (0, 0), 128)
    return mask.point([255 * (value == 128) for value in range(256)])


def draw_activity(background, version):
    far = background.filter(ImageFilter.MinFilter(5))
    rng = random.Random(version)
    cells = sorted((x, y) for x in range(GRID) for y in range(GRID) if far.getpixel((x + 1, y + 1)))
    draws = {cell: rng.random() for cell in cells}
    return {cell: "#0e4429" if draw < 0.11 else "#006d32" for cell, draw in draws.items() if draw < 0.13}


def build_cells(raw, version):
    quantized = quantize(raw)
    background = find_background(quantized)
    activity = draw_activity(background, version)
    colors = list(PALETTE.values())
    return [
        [
            ImageColor.getrgb(
                activity.get((x, y), EMPTY_TILE)
                if background.getpixel((x + 1, y + 1))
                else colors[quantized.getpixel((x, y))]
            )
            for x in range(GRID)
        ]
        for y in range(GRID)
    ]


def render_png(cells):
    image = Image.new("RGB", (SIZE, SIZE), GAP_COLOR)
    draw = ImageDraw.Draw(image)
    cell = SIZE / GRID
    gap = cell * 0.2
    tile = cell - gap
    for y, row in enumerate(cells):
        for x, color in enumerate(row):
            left = x * cell + gap / 2
            top = y * cell + gap / 2
            draw.rounded_rectangle((left, top, left + tile, top + tile), tile * 0.18, fill=color)
    return image


def render_ansi(cells):
    rows = [row[::2] for row in cells[::2]]
    return "".join(
        "".join("\x1b[38;2;%d;%d;%dm\x1b[48;2;%d;%d;%dm\u2580" % (top + bottom) for top, bottom in zip(upper, lower))
        + "\x1b[0m\n"
        for upper, lower in zip(rows[::2], rows[1::2])
    )


raw_path, version = sys.argv[1:]
cells = build_cells(Image.open(raw_path), version)
output = Path(__file__).resolve().parent.parent / "assets" / "releases"
output.mkdir(parents=True, exist_ok=True)
render_png(cells).save(output / f"v{version}.png")
(output / f"v{version}.ans").write_text(render_ansi(cells), encoding="utf-8")
