#!/usr/bin/env python3
"""Generate Better OpenCode app icons (original geometric mark, no trademark).

Mark: a terminal prompt -- accent chevron + green cursor bar -- on a dark
rounded square, using the UI palette from ui/styles.css. Rendered at
1024px and downscaled so every size is clean.

Usage: python3 generate_icons.py   (requires Pillow)
Outputs next to this script: 32x32.png, 128x128.png, 128x128@2x.png,
icon.png (512), icon.ico (multi-size), icon.icns (if Pillow supports it).
"""
from pathlib import Path

from PIL import Image, ImageDraw

HERE = Path(__file__).resolve().parent
SS = 1024  # supersample canvas

BG = (20, 23, 28, 255)        # --panel  #14171c
BORDER = (51, 59, 72, 255)    # --border-strong #333b48
ACCENT = (110, 168, 254, 255)  # --accent #6ea8fe
GREEN = (87, 185, 133, 255)   # --green  #57b985


def render(size: int) -> Image.Image:
    img = Image.new("RGBA", (SS, SS), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    s = SS / 512.0  # design units are 512-based

    # Rounded-square tile.
    inset, radius = 28 * s, 112 * s
    d.rounded_rectangle(
        [inset, inset, SS - inset, SS - inset],
        radius=radius, fill=BG, outline=BORDER, width=int(10 * s),
    )

    # Chevron ">" as a thick polyline with round caps/join.
    stroke = 52 * s
    pts = [(150 * s, 150 * s), (272 * s, 256 * s), (150 * s, 362 * s)]
    d.line(pts, fill=ACCENT, width=int(stroke), joint="curve")
    r = stroke / 2
    for x, y in pts:
        d.ellipse([x - r, y - r, x + r, y + r], fill=ACCENT)

    # Cursor bar "_" to the right of the chevron's lower half.
    d.rounded_rectangle(
        [312 * s, 340 * s, 396 * s, 384 * s], radius=22 * s, fill=GREEN
    )

    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    master = render(512)
    master.save(HERE / "icon.png")
    render(32).save(HERE / "32x32.png")
    render(128).save(HERE / "128x128.png")
    render(256).save(HERE / "128x128@2x.png")
    master.save(
        HERE / "icon.ico",
        sizes=[(16, 16), (24, 24), (32, 32), (48, 48), (64, 64),
               (128, 128), (256, 256)],
    )
    try:
        render(1024).save(HERE / "icon.icns")
        print("icon.icns written")
    except Exception as exc:  # Pillow build without ICNS support
        print(f"icon.icns skipped: {exc}")
    for name in ("32x32.png", "128x128.png", "128x128@2x.png",
                 "icon.png", "icon.ico", "icon.icns"):
        p = HERE / name
        if p.exists():
            print(name, p.stat().st_size, "bytes")


if __name__ == "__main__":
    main()
