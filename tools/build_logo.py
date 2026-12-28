#!/usr/bin/env python3
"""Draws Lyra's icon: three lines of lyrics, the one being sung lit, on a dark tile
with light running round its edge. Writes assets/logo/lyra.png, lyra.ico and tray-*.png."""
import pathlib
import numpy as np
from PIL import Image

OUT = pathlib.Path(__file__).resolve().parent.parent / "assets/logo"


def box(x, y, cx, cy, hx, hy, r):
    qx, qy = np.abs(x - cx) - hx + r, np.abs(y - cy) - hy + r
    return np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - r


def draw(n, tile=True):
    s = 6
    y, x = (np.mgrid[0 : n * s, 0 : n * s] + 0.5) / (n * s) * 2 - 1
    px = 2.0 / n
    img = np.zeros((n * s, n * s, 4))

    def over(color, a):
        a = np.clip(a, 0, 1)[..., None]
        img[..., :3] = np.array(color).reshape(img.shape[:2] + (3,) if np.ndim(color) == 3 else (1, 1, 3)) * a + img[..., :3] * (1 - a)
        img[..., 3:] = a + img[..., 3:] * (1 - a)

    pink, coral, red = np.array([1, 0.62, 0.66]), np.array([1, 0.49, 0.46]), np.array([0.93, 0.16, 0.25])
    small = n <= 32
    if tile:
        d = box(x, y, 0, 0, 0.94, 0.94, 0.42)
        over([0.055, 0.04, 0.045], (d < 0).astype(float))
        # The light: brightest at the lower left, gone at the upper right.
        run = np.clip(0.5 + 0.62 * (y - x) / 1.6, 0, 1)
        t = np.clip((x + 1) / 2, 0, 1)[..., None]
        col = pink * (1 - t) + red * t
        width = max(0.07, px * 1.1)
        edge = np.where(d < 0, np.exp(-((np.maximum(-d - width * 0.4, 0) / (width * (1.0 if small else 1.7))) ** 1.2)), 0)
        over(col, edge * run**1.4)
    k = 1.0 if tile else 1.45
    bar = 0.135 if small else 0.115
    t = np.clip((x / k + 0.6) / 1.2, 0, 1)[..., None]
    lit = pink * (1 - t) ** 1.5 + coral * (1 - (1 - t) ** 1.5)
    for cx, cy, hx, h, a, c in [(-0.16, -0.42, 0.40, bar, 0.42, coral), (0, 0, 0.6, bar * 1.55, 1, lit), (-0.24, 0.42, 0.32, bar, 0.42, coral)]:
        d = box(x, y, cx * k, cy * k, hx * k, h * k, h * k)
        over(c, (d < 0).astype(float) * a)
    out = img.reshape(n, s, n, s, 4).mean(axis=(1, 3))
    a = out[..., 3:]
    return Image.fromarray((np.clip(out, 0, 1) * 255 + 0.5).astype(np.uint8), "RGBA")


def straight(img):
    """Colours were mixed over black; undo that where the edge is soft."""
    v = np.asarray(img).astype(float) / 255
    a = v[..., 3:]
    v[..., :3] = np.where(a > 0, np.minimum(v[..., :3] / np.maximum(a, 1e-3), 1), 0)
    return Image.fromarray((v * 255 + 0.5).astype(np.uint8), "RGBA")


OUT.mkdir(parents=True, exist_ok=True)
sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
all_ = [straight(draw(n)) for n in sizes]
all_[-1].save(OUT / "lyra.png")
all_[-1].save(OUT / "lyra.ico", sizes=[(n, n) for n in sizes], append_images=all_[:-1])
straight(draw(32, tile=False)).save(OUT / "tray.png")
print("ok")
