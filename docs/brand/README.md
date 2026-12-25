# NetworthDB Brand Kit

The brand for **NetworthDB**, one place for bank accounts, statements and other personal finance information.

The mark is a **database with an N cut through it**: a navy cylinder of three layers, each with tally bars in its own color, and the letter N in the space between them. It is the original logo (`docs/images/networthdb-logo.png`) redrawn as vectors, so every size and variant comes from one source.

## What's Inside

- `logo/svg` and `logo/png`:
  - `networthdb-icon`: the mark on a white tile with a Line edge. The main icon.
  - `networthdb-icon-dark`: a white mark on a Navy tile, for places where a white tile is too bright.
  - `networthdb-mark`: the mark alone on a transparent background. `-white` is for dark backgrounds.
  - `networthdb-lockup`: icon and wordmark side by side. Use this wherever there is room. `-white` is for dark backgrounds.
  - `networthdb-stacked`: the mark above the wordmark, as in the original logo. `-white` is for dark backgrounds.
  - `networthdb-wordmark`: the name only. `-white` is for dark backgrounds.
  - `networthdb-monochrome`: one color, with the tally bars knocked out, for stamps and print. `-white` is for dark backgrounds.
  - `networthdb-favicon` (SVG only): a simplified mark with one bar for each layer and a bolder N, for 16 to 48 px.
  - `networthdb-maskable` (SVG only): a full white square with the mark inside the safe zone.
- `icons`: `favicon.ico` (16, 32, 48), `favicon.svg`, `icon-16` to `icon-1024` PNGs, `apple-touch-icon-180.png`, `android-chrome-192.png`, `android-chrome-512.png`, `maskable-512.png`.
- `social`: `github-avatar-500.png` and `banner-1280x640` (repository social preview).
- `colors`: `networthdb-tokens.css` (CSS variables, light and dark) and `tokens.json`.
- `scripts`: `build.py` rebuilds every other file here except this README.

## Quick Use

Website `<head>`:

```html
<link rel="icon" href="/favicon.ico" sizes="any">
<link rel="icon" href="/favicon.svg" type="image/svg+xml">
<link rel="apple-touch-icon" href="/apple-touch-icon-180.png">
```

Web manifest icons:

```json
"icons": [
  { "src": "/android-chrome-192.png", "sizes": "192x192", "type": "image/png" },
  { "src": "/android-chrome-512.png", "sizes": "512x512", "type": "image/png" },
  { "src": "/maskable-512.png", "sizes": "512x512", "type": "image/png", "purpose": "maskable" }
]
```

Repository social preview: Settings, General, Social preview, upload `social/banner-1280x640.png`.

## Icon Sizes

| Size | File | Notes |
| --- | --- | --- |
| 16, 32, 48 | `icon-16/32/48.png`, `favicon.ico` | Built from the simplified favicon mark |
| 64 to 1024 | `icon-64` to `icon-1024.png` | Full mark on the rounded tile |
| 180 | `apple-touch-icon-180.png` | Square, iOS rounds the corners |
| 192, 512 | `android-chrome-*.png` | Rounded tile |
| 512 | `maskable-512.png` | Square, the mark stays inside the center 80% circle |

Up to 48 px always use the favicon mark. The separate tally bars blur together at that size.

## Colors

| Name | Hex | Use |
| --- | --- | --- |
| Navy | #112A3F | Cylinder, wordmark and text on light (14.7:1 on white), dark tile |
| White | #FFFFFF | The N, the gaps between layers, light tile |
| Blue | #0752B3 | "DB" in the wordmark, links and accents on light (7.3:1 on white) |
| Green | #01AD35 | Tally bars of the top layer |
| Sky | #3EA6FE | Tally bars of the middle layer |
| Orange | #FE7B13 | Tally bars of the bottom layer |
| Surface | #F6F7F9 | Banner background, light surface |
| Line | #E1E5EB | Dividers, edge of the light tile |
| Muted | #566476 | Secondary text on light (6.0:1 on white) |
| Night | #0E151F | Dark canvas |
| Night Blue | #7FB0FF | "DB" and accents on dark (8.3:1 on Night) |

Green, Sky and Orange are for shapes only. On white they are 3.0:1 or less, too low for text.

## Typography

The wordmark is **Figtree**: Bold 700 for "Networth" and Regular 400 for "DB". It is the closest open font to the lettering of the original logo, and free under the SIL Open Font License. All text in the SVGs is converted to outlines, so no font is needed to show them.

## Usage Rules

- Write the name as "NetworthDB", one word with a capital N, D and B.
- Keep clear space around the logo equal to the width of the N's left stem.
- Don't recolor the layers or bars, change the number of bars, rotate the mark or add shadows and gradients.
- On photos or busy backgrounds use the icon on its tile, not the bare mark.

## Rebuild

Run from the repository root, with the [`@fontsource/figtree`](https://www.npmjs.com/package/@fontsource/figtree) package unpacked somewhere outside it:

```bash
pip install fonttools brotli cairosvg pillow
python3 docs/brand/scripts/build.py <path to figtree>/files
```

## Trademark

The NetworthDB™ name and logo are trademarks of this project. The repository's license does not cover them or the image files in this folder, and nobody may use them for another project. See [TRADEMARKS.md](../../TRADEMARKS.md).
