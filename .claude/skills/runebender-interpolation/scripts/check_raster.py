"""Render real 16 px and 20 px samples of a variable TTF, optionally to a new PNG."""

import argparse
import sys
from pathlib import Path

from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw, ImageFont


def render(path, names):
    weights = (400, 500, 600, 700)
    sizes = (16, 20)
    with TTFont(path) as font:
        axes = font["fvar"].axes
        if [(a.axisTag, a.minValue, a.defaultValue, a.maxValue) for a in axes] != [
                ("wght", 400, 400, 700)]:
            raise ValueError("expected a single wght axis, 400–700 with default 400")
        codes = {name: chr(code) for code, name in font.getBestCmap().items()}
    label = ImageFont.load_default()
    left = max(120, max(int(label.getlength(name)) for name in names) + 20)
    sheet = Image.new("L", (left + 4 * 104, 26 + 54 * len(names)), 255)
    draw = ImageDraw.Draw(sheet)
    for row, name in enumerate(names):
        draw.text((8, 48 + row * 54), name, fill=0, font=label)
    for column, weight in enumerate(weights):
        for index, size in enumerate(sizes):
            x = left + column * 104 + index * 50 + 24
            draw.text((x, 12), f"{weight}/{size}", fill=0, font=label, anchor="mm")
            face = ImageFont.truetype(str(path), size)
            face.set_variation_by_axes([weight])
            for row, name in enumerate(names):
                if name not in codes:
                    raise ValueError(f"{name}: no named cmap entry")
                token = codes[name]
                bounds = face.getbbox(token, anchor="ms")
                if (not face.getmask(token).getbbox() or bounds[0] < -24 or bounds[2] > 24
                        or bounds[1] < -34 or bounds[3] > 18):
                    raise ValueError(f"{name} {weight}/{size}: blank or outside sample cell")
                draw.text((x, 60 + row * 54), token, fill=0, font=face, anchor="ms")
    return sheet


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("font", type=Path)
    parser.add_argument("glyph", nargs="+")
    parser.add_argument("--png", type=Path, help="new sample sheet, never overwrite an existing file")
    args = parser.parse_args()
    sheet = render(args.font, args.glyph)
    if args.png:
        if args.png.suffix.lower() != ".png":
            raise ValueError("expected .png output")
        with args.png.open("xb") as output:
            sheet.save(output, format="PNG")
    print(f"{len(args.glyph) * 8} samples rendered. Visual assessment still required.")


if __name__ == "__main__":
    try:
        main()
    except (OSError, KeyError, ValueError) as error:
        sys.exit(f"STOP: {error}")
