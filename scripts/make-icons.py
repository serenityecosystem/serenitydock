"""Build every logo asset from the master logo.

Input:  docs/assets/logo-source.png  (white mark on transparent, any size)
Output: docs/assets/logo.png          white mark, 512 px, for dark backgrounds
        docs/assets/logo-light.png    dark mark, 512 px, for light backgrounds
        crates/sd-win/assets/icon-<n>.bgra       white mark, for dark taskbars
        crates/sd-win/assets/icon-dark-<n>.bgra  dark mark, for light taskbars
            Small system icons (tray, window) with no frame: the mark itself,
            as large as the icon allows. The app picks the set that matches
            the taskbar theme. 32-bit BGRA, straight alpha, top row first.

    python scripts/make-icons.py      (needs Pillow: pip install pillow)
"""
from PIL import Image

SRC = "docs/assets/logo-source.png"
DARK_INK = 22             # the light-background logo's darkest tone

src = Image.open(SRC).convert("RGBA")
# Drop near-invisible noise around the mark, then trim to it.
alpha = src.split()[3].point(lambda a: 0 if a < 12 else a)
src.putalpha(alpha)
src = src.crop(alpha.getbbox())
side = max(src.size)
square = Image.new("RGBA", (side, side), (255, 255, 255, 0))
square.paste(src, ((side - src.width) // 2, (side - src.height) // 2))


def padded(img, margin):
    """`img` centred on a transparent square `margin` larger on each side."""
    n = img.width + 2 * margin
    out = Image.new("RGBA", (n, n), (255, 255, 255, 0))
    out.paste(img, (margin, margin))
    return out


logo = padded(square, side // 12).resize((512, 512), Image.LANCZOS)
logo.save("docs/assets/logo.png", optimize=True)



def shade_dark(img):
    """The mark in a dark ink, keeping its shading and alpha."""
    r, g, b, a = img.split()
    lum = Image.merge("RGB", (r, g, b)).convert("L")
    ink = lum.point(lambda v: round(DARK_INK + (255 - v) * 0.6))
    return Image.merge("RGBA", (ink, ink, ink, a))


def icon(n, dark):
    # A hair of margin so antialiased edges are not clipped.
    inner = max(1, round(n * 0.96))
    mark = square.resize((inner * 8, inner * 8), Image.LANCZOS).resize((inner, inner), Image.LANCZOS)
    if dark:
        mark = shade_dark(mark)
    out = Image.new("RGBA", (n, n), (255, 255, 255, 0))
    off = (n - inner) // 2
    out.paste(mark, (off, off))
    return out


# Light-background version of the README logo: same shading, dark ink.
shade_dark(logo).save("docs/assets/logo-light.png", optimize=True)

for n in (16, 20, 24, 32, 40, 48, 64):
    for dark, name in ((False, f"icon-{n}"), (True, f"icon-dark-{n}")):
        r, g, b, a = icon(n, dark).split()
        with open(f"crates/sd-win/assets/{name}.bgra", "wb") as f:
            f.write(Image.merge("RGBA", (b, g, r, a)).tobytes())
print("logo and icons written")
