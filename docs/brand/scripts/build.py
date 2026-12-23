"""Build the NetworthDB brand kit.

Usage: python3 docs/brand/scripts/build.py <fonts_dir>

fonts_dir holds figtree-latin-400-normal.woff2 and figtree-latin-700-normal.woff2
from the npm package @fontsource/figtree (its files/ folder).
Needs: pip install fonttools brotli cairosvg pillow
"""

import json
import math
import sys
from pathlib import Path

import cairosvg
from fontTools.pens.boundsPen import BoundsPen
from fontTools.pens.svgPathPen import SVGPathPen
from fontTools.pens.transformPen import TransformPen
from fontTools.ttLib import TTFont
from PIL import Image

FONTS = Path(sys.argv[1])
OUT = Path(__file__).resolve().parent.parent
NAME, SLUG = "NetworthDB", "networthdb"

NAVY, WHITE, BLUE = "#112a3f", "#ffffff", "#0752b3"
GREEN, SKY, ORANGE = "#01ad35", "#3ea6fe", "#fe7b13"
SURFACE, LINE, MUTED = "#f6f7f9", "#e1e5eb", "#566476"
NIGHT, NIGHT_LINE, NIGHT_INK, NIGHT_MUTED, NIGHT_BLUE = (
    "#0e151f",
    "#263345",
    "#e8edf4",
    "#9aa8ba",
    "#7fb0ff",
)


def num(value):
    text = f"{value:.2f}".rstrip("0").rstrip(".")
    return "0" if text in ("-0", "") else text


class Font:
    def __init__(self, file):
        font = TTFont(FONTS / file)
        self.glyphs, self.cmap = font.getGlyphSet(), font.getBestCmap()
        self.upm = font["head"].unitsPerEm

    def text(self, text, size, x, y, tracking=0.0):
        """Outlined text with its left edge at x and baseline at y: path data and right edge."""
        scale = size / self.upm
        names = [self.cmap[ord(char)] for char in text]
        first = BoundsPen(self.glyphs)
        self.glyphs[names[0]].draw(first)
        cursor = x - (first.bounds[0] if first.bounds else 0) * scale
        pen, bounds = SVGPathPen(self.glyphs, ntos=num), BoundsPen(self.glyphs)
        for name in names:
            matrix = (scale, 0, 0, -scale, cursor, y)
            self.glyphs[name].draw(TransformPen(pen, matrix))
            self.glyphs[name].draw(TransformPen(bounds, matrix))
            cursor += self.glyphs[name].width * scale + tracking * size
        return pen.getCommands(), bounds.bounds[2]


BOLD, REGULAR = Font("figtree-latin-700-normal.woff2"), Font("figtree-latin-400-normal.woff2")

# The mark is drawn in the pixels of docs/images/networthdb-logo.png, then scaled into place.
CX, RX, LEFT, RIGHT, TOP, BOTTOM = 625, 334, 291, 959, 91, 936

FULL = {
    "lid": (198.5, 107.5),
    # Each layer: upper and lower ellipse as (centre y, vertical radius).
    "layers": [((226.5, 107.5), (396, 114)), ((430, 111), (604, 114)), ((642, 108), (815, 121))],
    "stem": (593, 655),
    "post": (835, 887),
    "diagonal": ((685, 509), (835, 745), (655, 608), (847, 903)),
    "foot": 912,
    # Tally bars: left x, width, top at the left edge, height, drop to the right edge.
    "bars": [
        (GREEN, [(362, 27, 334, 90, 8), (405, 27, 347, 90, 7), (450, 27, 359, 90, 6)]),
        (SKY, [(349, 26, 533, 93, 10), (391, 27, 548, 93, 9), (436, 27, 561, 93, 7), (482, 28, 571, 93, 5)]),
        (ORANGE, [(374, 28, 751, 94, 8), (423, 27, 765, 94, 7)]),
    ],
}
# For 16 to 48 px: wider gaps and N, and one bar for each layer.
SMALL = {
    "lid": (190, 99),
    "layers": [((245, 99), (380, 114)), ((438, 111), (586, 114)), ((646, 108), (815, 121))],
    "stem": (560, 655),
    "post": (800, 895),
    "diagonal": ((680, 493), (800, 690), (655, 640), (822, 914)),
    "foot": 936,
    "bars": [
        (GREEN, [(355, 130, 350, 78, 32)]),
        (SKY, [(355, 130, 548, 78, 32)]),
        (ORANGE, [(355, 130, 752, 82, 32)]),
    ],
}


def mark(shape, x, y, height, ink, bars=True):
    """The database cylinder with the N cut through it. bars=False knocks the tally bars out."""
    scale = height / (BOTTOM - TOP)

    def at(px, py):
        return f"{num(x + (px - LEFT) * scale)} {num(y + (py - TOP) * scale)}"

    def on(ellipse, px):
        return at(px, ellipse[0] + ellipse[1] * math.sqrt(max(0, 1 - ((px - CX) / RX) ** 2)))

    def arc(ellipse, px, rightward):
        radii = f"{num(RX * scale)} {num(ellipse[1] * scale)}"
        return f"A{radii} 0 0 {0 if rightward else 1} {on(ellipse, px)}"

    def band(upper, lower, start, end):
        return (
            f"M{on(upper, start)}{arc(upper, end, True)}"
            f"L{on(lower, end)}{arc(lower, start, False)}Z"
        )

    lid = shape["lid"]
    first, second, third = shape["layers"]
    stem, stem_end = shape["stem"]
    post, post_end = shape["post"]
    upper_start, upper_end, lower_start, lower_end = shape["diagonal"]
    radii = f"{num(RX * scale)} {num(lid[1] * scale)}"
    path = (
        f"M{at(LEFT, lid[0])}A{radii} 0 1 1 {at(RIGHT, lid[0])}A{radii} 0 1 1 {at(LEFT, lid[0])}Z"
        # Top layer, which runs down into the upper triangle of the N.
        f"M{on(first[0], LEFT)}{arc(first[0], RIGHT, True)}L{on(first[1], RIGHT)}"
        f"{arc(first[1], post, False)}L{at(*upper_end)}L{on(first[1], upper_start[0])}"
        f"{arc(first[1], LEFT, False)}Z"
        + band(*second, LEFT, stem)
        + band(*second, post_end, RIGHT)
        + band(*third, post_end, RIGHT)
    )
    base = f"M{on(third[0], LEFT)}{arc(third[0], stem, True)}"
    if shape["foot"] < BOTTOM:
        path += (
            f"{base}L{at(stem, shape['foot'])}L{at(stem_end, shape['foot'])}L{at(*lower_start)}"
            f"L{on(third[1], lower_end[0])}{arc(third[1], LEFT, False)}Z"
        )
    else:
        path += (
            f"{base}L{on(third[1], stem)}{arc(third[1], LEFT, False)}Z"
            f"M{at(*lower_start)}L{on(third[1], lower_end[0])}{arc(third[1], stem_end, False)}Z"
        )
    groups = []
    for color, items in shape["bars"]:
        data = "".join(
            f"M{at(bx, by)}L{at(bx + width, by + drop)}L{at(bx + width, by + drop + tall)}"
            f"L{at(bx, by + tall)}Z"
            for bx, width, by, tall, drop in items
        )
        groups.append((color, data))
    if not bars:
        path += "".join(data for _, data in groups)
        return f'<path fill="{ink}" fill-rule="evenodd" d="{path}"/>'
    return f'<path fill="{ink}" d="{path}"/>' + "".join(
        f'<path fill="{color}" d="{data}"/>' for color, data in groups
    )


def centred(shape, box, height, ink, bars=True):
    width = height * (RIGHT - LEFT) / (BOTTOM - TOP)
    return mark(shape, (box - width) / 2, (box - height) / 2, height, ink, bars)


def tile(fill, edge=None):
    if edge:
        return (
            f'<rect x="1" y="1" width="126" height="126" rx="27" fill="{fill}" '
            f'stroke="{edge}" stroke-width="2"/>'
        )
    return f'<rect width="128" height="128" rx="28" fill="{fill}"/>'


def svg(width, height, body):
    w, h = num(width), num(height)
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="{h}" '
        f'viewBox="0 0 {w} {h}" role="img" aria-label="{NAME}">{body}</svg>\n'
    )


def write(path, content):
    target = OUT / path
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(content)


def png(content, path, width):
    target = OUT / path
    target.parent.mkdir(parents=True, exist_ok=True)
    cairosvg.svg2png(bytestring=content.encode(), write_to=str(target), output_width=width)


def wordmark(size, x, y, ink, blue):
    """The name with "Networth" in bold and "DB" in regular, as in the original logo."""
    name, edge = BOLD.text("Networth", size, x, y, tracking=-0.005)
    suffix, end = REGULAR.text("DB", size, edge + size * 0.14, y, tracking=0.005)
    return f'<path fill="{ink}" d="{name}"/><path fill="{blue}" d="{suffix}"/>', end


icon_body = tile(WHITE, LINE) + centred(FULL, 128, 92, NAVY)
dark_body = tile(NAVY) + centred(FULL, 128, 92, WHITE)
small_body = tile(WHITE, LINE) + centred(SMALL, 128, 108, NAVY)
icon, icon_dark, favicon = (svg(128, 128, body) for body in (icon_body, dark_body, small_body))
square = svg(128, 128, f'<rect width="128" height="128" fill="{WHITE}"/>' + centred(FULL, 128, 92, NAVY))
maskable = svg(128, 128, f'<rect width="128" height="128" fill="{WHITE}"/>' + centred(FULL, 128, 78, NAVY))

logos = {
    "icon": (icon, 128),
    "icon-dark": (icon_dark, 128),
    "mark": (svg(128, 128, centred(FULL, 128, 120, NAVY)), 128),
    "mark-white": (svg(128, 128, centred(FULL, 128, 120, WHITE)), 128),
    "monochrome": (svg(128, 128, centred(FULL, 128, 120, "#000000", bars=False)), 128),
    "monochrome-white": (svg(128, 128, centred(FULL, 128, 120, WHITE, bars=False)), 128),
}
for suffix, ink, blue, body in (("", NAVY, BLUE, icon_body), ("-white", WHITE, NIGHT_BLUE, dark_body)):
    text, end = wordmark(80, 4, 76, ink, blue)
    logos[f"wordmark{suffix}"] = (svg(end + 4, 96, text), end + 4)
    text, end = wordmark(76, 156, 91, ink, blue)
    logos[f"lockup{suffix}"] = (svg(end + 4, 128, body + text), end + 4)
    text, end = wordmark(80, 4, 344, ink, blue)
    width = end + 4
    art = mark(FULL, (width - 260 * 668 / 845) / 2, 4, 260, ink)
    logos[f"stacked{suffix}"] = (svg(width, 368, art + text), width)

for name, (content, width) in logos.items():
    write(f"logo/svg/{SLUG}-{name}.svg", content)
    png(content, f"logo/png/{SLUG}-{name}.png", 512 if width == 128 else round(width * 2))
write(f"logo/svg/{SLUG}-favicon.svg", favicon)
write(f"logo/svg/{SLUG}-maskable.svg", maskable)

write("icons/favicon.svg", favicon)
for size in (16, 32, 48, 64, 128, 256, 512, 1024):
    png(favicon if size <= 48 else icon, f"icons/icon-{size}.png", size)
png(square, "icons/apple-touch-icon-180.png", 180)
png(icon, "icons/android-chrome-192.png", 192)
png(icon, "icons/android-chrome-512.png", 512)
png(maskable, "icons/maskable-512.png", 512)
frames = [Image.open(OUT / f"icons/icon-{size}.png").convert("RGBA") for size in (48, 32, 16)]
frames[0].save(
    OUT / "icons/favicon.ico", sizes=[(48, 48), (32, 32), (16, 16)], append_images=frames[1:]
)

png(square, "social/github-avatar-500.png", 500)
text, _ = wordmark(112, 96, 300, NAVY, BLUE)
lines = ("Bank accounts, statements and spending", "in one place, on your own server.")
tagline = "".join(
    f'<path fill="{MUTED}" d="{REGULAR.text(line, 34, 98, 372 + index * 48)[0]}"/>'
    for index, line in enumerate(lines)
)
banner = svg(
    1280,
    640,
    f'<rect width="1280" height="640" fill="{SURFACE}"/>{text}{tagline}'
    + mark(FULL, 836, 120, 400, NAVY),
)
write("social/banner-1280x640.svg", banner)
png(banner, "social/banner-1280x640.png", 1280)

light = {"canvas": WHITE, "surface": SURFACE, "line": LINE, "ink": NAVY, "muted": MUTED, "accent": BLUE}
dark = {
    "canvas": NIGHT,
    "surface": NAVY,
    "line": NIGHT_LINE,
    "ink": NIGHT_INK,
    "muted": NIGHT_MUTED,
    "accent": NIGHT_BLUE,
}
core = {"navy": NAVY, "white": WHITE, "blue": BLUE, "green": GREEN, "sky": SKY, "orange": ORANGE}


def variables(values):
    return "".join(f"  --ndb-{name}: {value};\n" for name, value in values.items())


write(
    f"colors/{SLUG}-tokens.css",
    f":root {{\n{variables(core)}\n{variables(light)}}}\n\n"
    f':root[data-theme="dark"] {{\n{variables(dark)}}}\n',
)
tokens = {
    "color": {"core": core, "light": light, "dark": dark},
    "font": {"wordmark": "Figtree 700 and 400"},
}
write("colors/tokens.json", json.dumps(tokens, indent=2) + "\n")


def luminance(color):
    channels = [int(color[i : i + 2], 16) / 255 for i in (1, 3, 5)]
    red, green, blue = (c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4 for c in channels)
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue


def contrast(one, two):
    high, low = sorted((luminance(one), luminance(two)), reverse=True)
    return round((high + 0.05) / (low + 0.05), 1)


for theme in (light, dark):
    print({name: contrast(theme[name], theme["canvas"]) for name in ("ink", "muted", "accent")})
print({name: (contrast(core[name], WHITE), contrast(core[name], NAVY)) for name in ("green", "sky", "orange")})
