"""Focal app icon concepts: each one is "something sharp in a blurred world".

Procedural and deterministic (fixed seeds): every variant is drawn here
from noise, shapes and filters, with no source images. The painterly
texture comes from ImageMagick's oil-paint filter, like Chat's icon.

    python3 -m venv .venv && .venv/bin/pip install numpy pillow
    .venv/bin/python assets/icon/make_icons.py [variant ...]

Writes assets/icon/variants/<name>.png (1024 px, macOS icon shape, with
shadow) and assets/icon/variants/sheet.png (all of them, large and small).

    .venv/bin/python assets/icon/make_icons.py --export 1-iris

turns the chosen variant into what the app uses: assets/AppIcon.icns, the
Settings window's logo, and the menu-bar glyphs (drawn to match it).
Needs `magick` (ImageMagick 7) on PATH, and `iconutil` for --export.
"""

import subprocess
import sys
import tempfile
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter, ImageFont

ROOT = Path(__file__).resolve().parent
OUT = ROOT / "variants"
N = 1024
F = np.float32

# The macaw palette Chat's icon is painted in, pushed a little.
MACAW = ["#e5262a", "#ff6a1a", "#ffc53d", "#16b97a", "#0fa3c9", "#2457d6", "#7b3fe4"]


# ----- helpers -------------------------------------------------------------


def hexc(h):
    h = h.lstrip("#")
    return np.array([int(h[i : i + 2], 16) / 255 for i in (0, 2, 4)], F)


def grid(n=N):
    """x, y in [-1, 1], y pointing down."""
    c = ((np.arange(n, dtype=F) + 0.5) / n * 2 - 1).astype(F)
    return np.meshgrid(c, c)


def smooth(e0, e1, v):
    t = np.clip((v - e0) / (e1 - e0), 0, 1)
    return t * t * (3 - 2 * t)


def vnoise(shape, cells, rng):
    """Smooth value noise in [0, 1] of `shape` (h, w), `cells` lattice cells."""
    h, w = shape
    ch, cw = (cells, cells) if np.isscalar(cells) else cells
    a = rng.random((ch + 1, cw + 1)).astype(F)
    img = Image.fromarray(a, mode="F").resize((w, h), Image.BICUBIC)
    return np.asarray(img, F).clip(0, 1)


def fbm(shape, cells, octaves, rng):
    total = np.zeros(shape, F)
    amp, norm = 1.0, 0.0
    for o in range(octaves):
        total += amp * vnoise(shape, cells * 2**o, rng)
        norm += amp
        amp *= 0.5
    total /= norm
    return (total - total.min()) / (np.ptp(total) + 1e-6)


def ramp(t, stops):
    """Colour ramp: `stops` is [(position, '#hex'), ...]."""
    pos = np.array([p for p, _ in stops], F)
    cols = np.stack([hexc(c) for _, c in stops])
    return np.stack([np.interp(t, pos, cols[:, i]) for i in range(3)], -1).astype(F)


def to_pil(a):
    return Image.fromarray((np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8))


def from_pil(img):
    return np.asarray(img.convert("RGB"), F) / 255


def blur(a, radius):
    return from_pil(to_pil(a).filter(ImageFilter.GaussianBlur(radius)))


def oil(a, radius):
    """ImageMagick's oil-paint filter: the brush texture of Chat's icon."""
    with tempfile.TemporaryDirectory() as d:
        src, dst = Path(d) / "in.png", Path(d) / "out.png"
        to_pil(a).save(src)
        subprocess.run(["magick", str(src), "-paint", str(radius), str(dst)], check=True)
        return from_pil(Image.open(dst))


def mix(a, b, t):
    t = t[..., None] if np.ndim(t) == 2 else t
    return a * (1 - t) + b * t


def blob(x, y, cx, cy, rad):
    return np.exp(-((x - cx) ** 2 + (y - cy) ** 2) / (rad * rad)).astype(F)


def strokes_painting(rng, count=420, bg="#0b0a10", angle=-0.5, palette=MACAW):
    """Curving, bristled brush strokes that follow a flow field, over a soft
    underpainting, then oil paint: close to Chat's painted look."""
    x, y = grid()
    under = np.zeros((N, N, 3), F) + hexc(bg)
    for _ in range(14):
        cx, cy = rng.uniform(-1.1, 1.1, 2)
        under += hexc(palette[rng.integers(len(palette))]) * blob(x, y, cx, cy, rng.uniform(0.25, 0.6))[..., None] * 0.35
    img = to_pil(under)
    d = ImageDraw.Draw(img)
    flow = vnoise((N, N), 3, rng) * 3.2 + angle - 1.6
    for i in range(count):
        px_, py_ = rng.random() * N, rng.random() * N
        width = (14 + rng.random() * 40) * (1.0 if i < count * 0.7 else 0.5)
        steps = int(10 + rng.random() * 30)
        base = hexc(palette[rng.integers(len(palette))]) * (0.5 + 0.65 * rng.random())
        pts = [(px_, py_)]
        for _ in range(steps):
            a = flow[int(py_) % N, int(px_) % N]
            px_, py_ = px_ + np.cos(a) * 7, py_ + np.sin(a) * 7
            pts.append((px_, py_))
        pts = np.array(pts)
        tangent = np.gradient(pts, axis=0)
        normal = np.stack([-tangent[:, 1], tangent[:, 0]], 1)
        normal /= np.linalg.norm(normal, axis=1, keepdims=True) + 1e-6
        bristles = 7
        for b in range(bristles):
            off = (b / (bristles - 1) - 0.5) * width
            col = np.clip(base * (0.8 + 0.4 * rng.random()) + rng.normal(0, 0.03, 3), 0, 1)
            line = pts + normal * off
            d.line([tuple(v) for v in line], fill=tuple(int(c * 255) for c in col), width=int(width / bristles + 3), joint="curve")
    painted = oil(from_pil(img), 3)
    # A little canvas grain.
    return np.clip(painted * (0.94 + 0.12 * vnoise((N, N), 300, rng))[..., None], 0, 1)


# ----- the macOS icon shape ------------------------------------------------


def finish(art, name):
    """Art (N×N) → 1024 px icon: 824 px rounded square, rim and shadow."""
    size, inset = 824, 100
    body = to_pil(art).resize((size, size), Image.LANCZOS)
    s = 3
    c = ((np.arange(size * s, dtype=F) + 0.5) / (size * s) * 2 - 1).astype(F)
    X, Y = np.meshgrid(c, c)
    # A superellipse is close to Apple's continuous-corner icon shape.
    inside = (np.abs(X) ** 5 + np.abs(Y) ** 5 <= 1).astype(np.uint8) * 255
    mask = Image.fromarray(inside).resize((size, size), Image.LANCZOS)
    canvas = Image.new("RGBA", (1024, 1024), (0, 0, 0, 0))
    shadow = Image.new("L", (1024, 1024), 0)
    shadow.paste(mask, (inset, inset + 10))
    shadow = shadow.filter(ImageFilter.GaussianBlur(14)).point(lambda v: v * 0.45)
    canvas.paste(Image.new("RGBA", (1024, 1024), (0, 0, 0, 255)), (0, 0), shadow)
    canvas.paste(body.convert("RGBA"), (inset, inset), mask)
    # A thin light rim, like Chat's.
    rim = Image.fromarray(
        np.clip(np.asarray(mask, np.int16) - np.asarray(mask.filter(ImageFilter.MinFilter(5)), np.int16), 0, 255).astype(np.uint8)
    ).point(lambda v: v * 0.22)
    full_rim = Image.new("L", (1024, 1024), 0)
    full_rim.paste(rim, (inset, inset))
    canvas.paste(Image.new("RGBA", (1024, 1024), (255, 255, 255, 255)), (0, 0), full_rim)
    OUT.mkdir(parents=True, exist_ok=True)
    canvas.save(OUT / f"{name}.png")
    return canvas


# ----- 1. Iris -------------------------------------------------------------


def iris():
    rng = np.random.default_rng(7)
    x, y = grid()
    r = np.hypot(x, y)
    th = np.arctan2(y, x)
    # The world around it: dark, with warm and cool colour in the dark.
    world = np.zeros((N, N, 3), F) + hexc("#07060a")
    for _ in range(26):
        cx, cy = rng.uniform(-1.1, 1.1, 2)
        world += hexc(MACAW[rng.integers(len(MACAW))]) * blob(x, y, cx, cy, rng.uniform(0.12, 0.4))[..., None] * rng.uniform(0.15, 0.45)
    world = oil(world, 6)

    Rp, Ri = 0.215, 0.66
    ang = (th + np.pi) / (2 * np.pi)
    wobble = vnoise((N, N), 5, rng)
    # Fibres: random brightness per angle, stretched along the radius and
    # waving a little as they go out.
    wt = 1400
    fib = rng.random(wt).astype(F)
    fib = np.convolve(np.r_[fib[-3:], fib, fib[:3]], np.ones(4) / 4, "same")[3:-3]
    u = np.clip((r - Rp) / (Ri - Rp), 0, 1)
    ti = ((ang + 0.0035 * np.sin(u * 9 + wobble * 4)) * wt).astype(int) % wt
    fibres = fib[ti]
    fibres = fibres * (0.6 + 0.4 * vnoise((N, N), 40, rng))
    angular = vnoise((1, 1024), (1, 7), rng)[0][(ang * 1023).astype(int)]
    u2 = np.clip(u + 0.14 * (angular - 0.5), 0, 1)
    col = ramp(
        u2,
        [(0.0, "#ffe27a"), (0.14, "#ffb22b"), (0.3, "#ff5a1f"), (0.45, "#e5262a"), (0.62, "#16b97a"), (0.8, "#0fa3c9"), (0.93, "#2457d6"), (1.0, "#0a1030")],
    )
    col *= (0.45 + 1.0 * fibres)[..., None]
    # The collarette: a bright, ragged ring a little way out.
    ring_at = 0.2 + 0.05 * (vnoise((1, 1024), (1, 24), rng)[0][(ang * 1023).astype(int)] - 0.5)
    col += hexc("#ffd36b") * (np.exp(-(((u - ring_at) / 0.035) ** 2)) * 0.55)[..., None]
    # Crypts: dark pits in the middle band.
    for _ in range(55):
        a = rng.random() * 2 * np.pi
        rr = Rp + (Ri - Rp) * rng.uniform(0.3, 0.75)
        col *= (1 - 0.6 * blob(x, y, np.cos(a) * rr, np.sin(a) * rr, rng.uniform(0.012, 0.03)))[..., None]
    col *= (1 - 0.9 * smooth(0.8, 1.0, u))[..., None]  # limbal ring
    col *= (1.08 - 0.25 * (x + y))[..., None]  # lit from top left
    pupil = r < Rp * (1 + 0.04 * (wobble - 0.5))
    col[pupil] = hexc("#040407") + hexc("#0c1b3a") * (r[pupil] / Rp)[..., None] ** 4
    eye = mix(world, col, smooth(Ri + 0.006, Ri - 0.006, r))
    eye = oil(eye, 2)
    # Focus: sharp in the middle, dissolving outwards.
    eye = mix(eye, blur(eye, 26), smooth(0.6, 0.98, r))
    eye += np.array([1, 1, 1], F) * (blob(x * 1.25, y, -0.2, -0.2, 0.075) ** 1.5 * 0.95)[..., None]  # catchlight
    eye += np.array([1, 1, 1], F) * (blob(x, y, 0.13, 0.12, 0.025) * 0.6)[..., None]
    eye *= (1 - 0.35 * smooth(0.9, 1.45, r))[..., None]
    return eye


# ----- 2. Window -----------------------------------------------------------


def window():
    rng = np.random.default_rng(11)
    painting = strokes_painting(rng)
    blurred = blur(painting, 30) * 0.85
    img = to_pil(blurred).convert("RGBA")
    x0, y0, x1, y1, rad = 196, 268, 828, 770, 46
    # Shadow under the window.
    sh = Image.new("L", (N, N), 0)
    ImageDraw.Draw(sh).rounded_rectangle([x0, y0 + 26, x1, y1 + 26], rad, fill=200)
    img.paste(Image.new("RGBA", (N, N), (0, 0, 0, 255)), (0, 0), sh.filter(ImageFilter.GaussianBlur(34)))
    # The window shows the painting, sharp.
    m = Image.new("L", (N, N), 0)
    ImageDraw.Draw(m).rounded_rectangle([x0, y0, x1, y1], rad, fill=255)
    sharp = to_pil(np.clip(painting * 1.12, 0, 1)).convert("RGBA")
    img.paste(sharp, (0, 0), m)
    d = ImageDraw.Draw(img)
    # Title bar: dark glass with the three buttons.
    bar = Image.new("L", (N, N), 0)
    ImageDraw.Draw(bar).rounded_rectangle([x0, y0, x1, y1], rad, fill=255)
    ImageDraw.Draw(bar).rectangle([x0, y0 + 70, x1, y1], fill=0)
    img.paste(Image.new("RGBA", (N, N), (22, 22, 28, 235)), (0, 0), bar)
    for i, c in enumerate(["#ff5f57", "#febc2e", "#28c840"]):
        cx, cy = x0 + 48 + i * 38, y0 + 35
        d.ellipse([cx - 12, cy - 12, cx + 12, cy + 12], fill=c)
    d.rounded_rectangle([x0, y0, x1, y1], rad, outline=(255, 255, 255, 80), width=3)
    return from_pil(img)


# ----- 3. Wiped glass ------------------------------------------------------


def wiped_glass():
    rng = np.random.default_rng(23)
    x, y = grid()
    t = (y + 1) / 2
    scene = ramp(t, [(0.0, "#2a1366"), (0.22, "#7a2a8c"), (0.42, "#ef4f7a"), (0.56, "#ff8f3f"), (0.64, "#ffd277")])
    sun_x, sun_y = 0.0, 0.05
    scene = mix(scene, np.broadcast_to(hexc("#fff6d2"), scene.shape), np.clip(blob(x, y, sun_x, sun_y, 0.16) ** 0.6 * 1.3, 0, 1))
    scene += hexc("#ffb15c") * (blob(x, y, sun_x, sun_y, 0.55) * 0.35)[..., None]
    for base, amp, cells, colour in [(0.6, 0.06, 5, "#c0436e"), (0.66, 0.07, 7, "#6d2160"), (0.75, 0.08, 4, "#2a0f3a"), (0.88, 0.05, 9, "#0e0716")]:
        ridge = base + amp * (vnoise((1, N), (1, cells), rng)[0] - 0.5) + 0.02 * (vnoise((1, N), (1, cells * 6), rng)[0] - 0.5)
        top = ridge[np.newaxis, :] * 2 - 1
        haze = np.clip(1 - (y - top) * 2.5, 0, 1) * 0.3
        layer = hexc(colour) + hexc("#ff9a52") * haze[..., None]
        scene = np.where((y > top)[..., None], layer, scene)
    # The sun's path on the water below the near hills.
    scene = oil(scene, 4)

    # Fog on the glass: pale, uneven.
    fog_amount = 0.55 + 0.25 * fbm((N, N), 3, 5, rng)
    fogged = mix(blur(scene, 30) * 1.05, np.broadcast_to(hexc("#eef0f8"), scene.shape), fog_amount * 0.7)
    # The wiped patch: an uneven circle round the sun, plus two drips.
    r = np.hypot(x - sun_x, y - sun_y - 0.08)
    th = np.arctan2(y - sun_y - 0.08, x - sun_x)
    edge_at = 0.5 + 0.05 * (vnoise((1, 1024), (1, 9), rng)[0] - 0.5)  # by angle
    edge = edge_at[(((th + np.pi) / (2 * np.pi)) * 1023).astype(int)]
    clear = smooth(edge + 0.014, edge - 0.014, r)
    for dx, length in [(-0.2, 0.3), (0.24, 0.18)]:
        bottom = 0.58 + length
        trail = smooth(0.024, 0.012, np.abs(x - dx - 0.012 * np.sin(y * 9))) * (y > 0.4) * (y < bottom)
        clear = np.maximum(clear, trail * 0.85)
    img = mix(fogged, scene, clear)

    # Condensation: droplets on the fog, beads along the wiped edge.
    drops = []
    for _ in range(460):
        drops.append((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(3, 9) * rng.uniform(0.6, 1) / 512))
    for _ in range(60):
        drops.append((rng.uniform(-1, 1), rng.uniform(-1, 1), rng.uniform(10, 22) / 512))
    for k in range(80):
        a = k / 80 * 2 * np.pi + rng.normal(0, 0.02)
        e = edge_at[int(((a + np.pi) % (2 * np.pi)) / (2 * np.pi) * 1023)] + rng.uniform(0.012, 0.04)
        drops.append((sun_x + np.cos(a) * e, sun_y + 0.08 + np.sin(a) * e, rng.uniform(6, 14) / 512))
    px = lambda v: int((v + 1) / 2 * N)  # noqa: E731
    for cx, cy, rad in drops:
        if clear[min(max(px(cy), 0), N - 1), min(max(px(cx), 0), N - 1)] > 0.5:
            continue
        rp = rad * N / 2
        x0, x1 = max(px(cx) - int(rp) - 2, 0), min(px(cx) + int(rp) + 3, N)
        y0, y1 = max(px(cy) - int(rp) - 2, 0), min(px(cy) + int(rp) + 3, N)
        if x0 >= x1 or y0 >= y1:
            continue
        lx = (x[y0:y1, x0:x1] - cx) / rad
        ly = (y[y0:y1, x0:x1] - cy) / rad
        d = np.hypot(lx, ly)
        cover = np.clip((1 - d) * rp + 0.5, 0, 1)
        # A drop is a little lens: it shows the scene behind it, sharp and
        # flipped, so the glass sparkles with tiny suns.
        sy = np.clip((y0 + y1) - np.arange(y0, y1), 0, N - 1)
        lens = scene[sy][:, x0:x1] * 0.9 + 0.08
        rim = np.exp(-(((d - 0.88) / 0.12) ** 2)) * (0.35 + 0.65 * np.clip(-ly, 0, 1))
        cres = np.exp(-(((d - 0.62) / 0.22) ** 2)) * np.clip(ly, 0, 1) ** 2
        spec = np.clip(1 - np.hypot(lx + 0.35, ly + 0.4) / 0.24, 0, 1)
        patch = lens * (1 - 0.5 * rim)[..., None] + (0.5 * cres + 0.95 * np.sqrt(spec))[..., None]
        img[y0:y1, x0:x1] = mix(img[y0:y1, x0:x1], np.clip(patch, 0, 1), cover)
    return img


# ----- 4. Aperture ---------------------------------------------------------


def aperture():
    """Drawn at twice the size and scaled down, for clean blade edges."""
    rng = np.random.default_rng(31)
    n2 = N * 2
    x, y = grid(n2)
    r = np.hypot(x, y)
    th = np.arctan2(y, x)
    n = 7
    seg = 2 * np.pi / n
    Rh = 0.24
    phi = 0.3
    poly = r * np.cos(((th - phi) % seg) - seg / 2)
    hole = poly < Rh * np.cos(np.pi / n)
    spin = th + 1.05 * np.log(np.maximum(r, 1e-3) / Rh) + phi
    k = np.floor((spin % (2 * np.pi)) / seg).astype(int) % n
    frac = (spin % seg) / seg
    palette = np.stack([hexc(c) for c in MACAW])
    col = palette[k]
    shade = 0.45 + 0.75 * frac**1.4
    col = col * shade[..., None]
    col += (np.exp(-(((frac - 0.86) / 0.05) ** 2)) * 0.35)[..., None]  # glossy edge
    col *= (1 - 0.75 * smooth(0.06, 0.0, frac))[..., None]  # the next blade's shadow
    col *= (1 - 0.35 * smooth(0.45, 0.86, r))[..., None]
    col = oil(col, 3)
    # Ring and surroundings.
    ring = (r > 0.84) & (r < 0.97)
    metal = ramp(np.clip((-y + 1) / 2, 0, 1), [(0, "#0c0c10"), (0.5, "#2a2b33"), (1, "#5a5d6a")])
    col = np.where(ring[..., None], metal * (0.85 + 0.3 * vnoise((n2, n2), 60, rng))[..., None], col)
    col = np.where((r >= 0.97)[..., None], hexc("#0a0a0e") + hexc("#ff6a1a") * (blob(x, y, 0, 0, 1.2) * 0.06)[..., None], col)
    col *= (1 - 0.6 * np.exp(-(((r - 0.845) / 0.012) ** 2)))[..., None]
    # The opening: deep black, with one sharp point of light.
    inner = hexc("#020204") + hexc("#0f2a5a") * (smooth(0.0, Rh, r) * 0.6)[..., None]
    star = np.exp(-np.abs(x) / 0.005) * np.exp(-np.abs(y) / 0.14) + np.exp(-np.abs(y) / 0.005) * np.exp(-np.abs(x) / 0.14)
    star = star * 0.9 + blob(x, y, 0, 0, 0.03) * 1.2 + blob(x, y, 0, 0, 0.09) * 0.25
    inner = inner + hexc("#fff4d6") * star[..., None]
    col = np.where(hole[..., None], inner, col)
    edge = np.exp(-(((poly - Rh * np.cos(np.pi / n)) / 0.004) ** 2)) * (r < 0.5)
    col += hexc("#ffd27a") * (edge * 0.5)[..., None]
    col = mix(col, blur(col, 20), smooth(0.55, 0.84, r) * (r < 0.84))
    return from_pil(to_pil(col).resize((N, N), Image.LANCZOS))


# ----- 5. Bokeh ------------------------------------------------------------


def bokeh():
    rng = np.random.default_rng(47)
    x, y = grid()
    neon = ["#ff2e7e", "#ff9f1c", "#ffd60a", "#2ec4b6", "#3a86ff", "#8338ec", "#06d6a0", "#ff5d3d"]
    s = 0.37
    lights = [(rng.uniform(-1.05, 1.05), rng.uniform(-1.05, 1.05)) for _ in range(80)]
    lights += [(rng.uniform(-s + 0.06, s - 0.06), rng.uniform(-s + 0.06, s - 0.06)) for _ in range(16)]
    soft = np.zeros((N, N, 3), F)
    sharp = np.zeros((N, N, 3), F)
    for cx, cy in lights:
        c = hexc(neon[rng.integers(len(neon))])
        b = rng.uniform(0.5, 1.0)
        rad = rng.uniform(0.07, 0.22)
        d = np.hypot(x - cx, y - cy) / rad
        soft += c * (smooth(1.0, 0.93, d) * (0.5 + 0.5 * smooth(0.7, 0.97, d)) * b * 0.5)[..., None]
        p = np.hypot(x - cx, y - cy)
        glint = np.exp(-np.abs(x - cx) / 0.003) * np.exp(-np.abs(y - cy) / 0.04) + np.exp(-np.abs(y - cy) / 0.003) * np.exp(-np.abs(x - cx) / 0.04)
        sharp += c * (np.exp(-((p / 0.012) ** 2)) * 3.0 * b + np.exp(-((p / 0.04) ** 2)) * 0.5 * b + glint * 0.8 * b)[..., None]
    soft = blur(1 - np.exp(-soft * 1.3), 5)
    sharp = 1 - np.exp(-sharp * 1.5)
    base = ramp((y + 1) / 2, [(0, "#0a0b1f"), (1, "#020206")])
    frame = smooth(s + 0.02, s - 0.02, np.maximum(np.abs(x), np.abs(y)))
    # In the frame: the same night, in focus (dimmed bokeh, sharp lights).
    img = base + mix(soft, np.clip(soft * 0.25 + sharp, 0, 1), frame)
    pil = to_pil(img)
    half, arm, w = s * N / 2, 118, 18
    c0, c1 = N / 2 - half, N / 2 + half

    def brackets(draw):
        for cx, cy, sx, sy in [(c0, c0, 1, 1), (c1, c0, -1, 1), (c0, c1, 1, -1), (c1, c1, -1, -1)]:
            draw.line([(cx, cy + sy * arm), (cx, cy), (cx + sx * arm, cy)], fill=(255, 255, 255), width=w, joint="curve")
            for qx, qy in [(cx, cy + sy * arm), (cx + sx * arm, cy), (cx, cy)]:
                draw.ellipse([qx - w / 2, qy - w / 2, qx + w / 2, qy + w / 2], fill=(255, 255, 255))

    glow = Image.new("RGB", (N, N), 0)
    brackets(ImageDraw.Draw(glow))
    glow = glow.filter(ImageFilter.GaussianBlur(16))
    pil = Image.fromarray(np.clip(np.asarray(pil, np.int16) + (np.asarray(glow, np.int16) * 0.5).astype(np.int16), 0, 255).astype(np.uint8))
    brackets(ImageDraw.Draw(pil))
    return from_pil(pil)


# ----- 6. Half moon --------------------------------------------------------


def half_moon():
    rng = np.random.default_rng(59)
    x, y = grid()
    r = np.hypot(x, y)
    painting = strokes_painting(rng, count=300, angle=0.9)
    frosted = mix(blur(painting, 26), np.broadcast_to(hexc("#e7ebf6"), painting.shape), 0.2)
    face = np.where((x < 0)[..., None], np.clip(painting * 1.1, 0, 1), frosted)
    R = 0.68
    disc = smooth(R + 0.004, R - 0.004, r)
    bg = ramp((y + 1) / 2, [(0, "#16131f"), (1, "#07060a")])
    bg += blur(painting, 60) * (0.22 * smooth(1.2, 0.5, r))[..., None]
    img = mix(bg, face, disc)
    img += (np.exp(-(((r - R) / 0.006) ** 2)) * 0.35)[..., None]  # rim
    seam = np.exp(-((x / 0.004) ** 2)) * disc
    img += (seam * 0.45)[..., None]
    return img


VARIANTS = {
    "1-iris": iris,
    "2-window": window,
    "3-wiped-glass": wiped_glass,
    "4-aperture": aperture,
    "5-bokeh": bokeh,
    "6-half-moon": half_moon,
}


def sheet(icons):
    """All variants: big, then at Dock and menu sizes on light and dark."""
    cell_w, cell_h, pad = 560, 560, 30
    cols = 3
    rows = (len(icons) + cols - 1) // cols
    img = Image.new("RGB", (cols * cell_w + pad, rows * cell_h + pad), "#1c1c20")
    d = ImageDraw.Draw(img)
    try:
        font = ImageFont.truetype("/System/Library/Fonts/SFNS.ttf", 26)
    except OSError:
        font = ImageFont.load_default()
    for i, (name, icon) in enumerate(icons.items()):
        ox, oy = pad + (i % cols) * cell_w, pad + (i // cols) * cell_h
        d.text((ox + 6, oy), name, fill="#e8e8ee", font=font)
        img.paste(icon.resize((360, 360), Image.LANCZOS), (ox - 10, oy + 36), icon.resize((360, 360), Image.LANCZOS))
        for j, (chip, size) in enumerate([("#ececf0", 128), ("#ececf0", 64), ("#ececf0", 32), ("#2a2a30", 64), ("#2a2a30", 32)]):
            cy = oy + 46 + [0, 140, 214, 262, 336][j]
            d.rounded_rectangle([ox + 360, cy, ox + 360 + 150, cy + max(size + 12, 44)], 10, fill=chip)
            small = icon.resize((size, size), Image.LANCZOS)
            img.paste(small, (ox + 360 + (150 - size) // 2, cy + 6), small)
    img.save(OUT / "sheet.png")


# ----- what the app uses ----------------------------------------------------

REPO = ROOT.parent.parent
MENUBAR = REPO / "crates" / "macos" / "assets"
SETTINGS_LOGO = REPO / "crates" / "settings" / "ui" / "logo.png"


def menubar_glyph(state):
    """The menu-bar icon, 18 pt (36 px @2x), black on clear: macOS tints
    template images for light and dark menu bars. The iris, simplified to
    what reads at that size: ring, fibres, pupil with a catchlight. Off: a
    dashed ring and an empty pupil. Paused: the iris, struck through."""
    ss = 8
    S = 36 * ss
    pt = 2 * ss  # one point at @2x
    c = S / 2
    img = Image.new("L", (S, S), 0)
    d = ImageDraw.Draw(img)
    R, ring = 7.7 * pt, 1.5 * pt
    if state == "off":
        dashes = 12
        for i in range(dashes):
            a0 = i / dashes * 360 + 6
            d.arc([c - R, c - R, c + R, c + R], a0, a0 + 360 / dashes * 0.55, fill=255, width=int(ring))
        pr = 3.1 * pt
        d.ellipse([c - pr, c - pr, c + pr, c + pr], outline=255, width=int(1.3 * pt))
    else:
        # The iris: a translucent disc (grey once tinted) with fine fibres
        # from the pupil out to a solid ring.
        d.ellipse([c - R, c - R, c + R, c + R], fill=45)
        for i in range(16):
            a = i / 16 * 2 * np.pi + np.pi / 16
            r0, r1 = 3.2 * pt, 6.6 * pt
            d.line([(c + np.cos(a) * r0, c + np.sin(a) * r0), (c + np.cos(a) * r1, c + np.sin(a) * r1)], fill=200, width=int(0.7 * pt))
        d.ellipse([c - R, c - R, c + R, c + R], outline=255, width=int(ring))
        pr = 3.1 * pt
        d.ellipse([c - pr, c - pr, c + pr, c + pr], fill=255)
        hx, hy, hr = c - 1.0 * pt, c - 1.0 * pt, 0.85 * pt
        d.ellipse([hx - hr, hy - hr, hx + hr, hy + hr], fill=0)
        if state == "paused":
            a, b = (c - 6.2 * pt, c - 6.2 * pt), (c + 6.2 * pt, c + 6.2 * pt)
            d.line([a, b], fill=0, width=int(3.6 * pt))
            d.line([a, b], fill=255, width=int(1.5 * pt))
    alpha = img.resize((36, 36), Image.LANCZOS)
    out = Image.new("RGBA", (36, 36), (0, 0, 0, 0))
    out.putalpha(alpha)
    return out


def export(name):
    icon = Image.open(OUT / f"{name}.png").convert("RGBA")
    # The .icns holds the art full-bleed: since macOS 26 the system cuts
    # app icons to its own rounded shape, and an icon with the shape, margin
    # and shadow drawn in (as in variants/) gets shrunk onto a grey plate.
    # (On macOS 25 and older a full-bleed icon shows as a plain square.)
    art = to_pil(VARIANTS[name]()).convert("RGBA")
    with tempfile.TemporaryDirectory() as tmp:
        iconset = Path(tmp) / "AppIcon.iconset"
        iconset.mkdir()
        for size in (16, 32, 128, 256, 512):
            art.resize((size, size), Image.LANCZOS).save(iconset / f"icon_{size}x{size}.png")
            art.resize((size * 2, size * 2), Image.LANCZOS).save(iconset / f"icon_{size}x{size}@2x.png")
        subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(REPO / "assets" / "AppIcon.icns")], check=True)
    # The Settings window's logo: the icon's body, no margin or shadow.
    icon.crop((100, 100, 924, 924)).resize((128, 128), Image.LANCZOS).save(SETTINGS_LOGO)
    MENUBAR.mkdir(parents=True, exist_ok=True)
    for state in ("on", "off", "paused"):
        menubar_glyph(state).save(MENUBAR / f"menubar-{state}.png")
    # A preview of the glyphs, large, on light and dark menu bars.
    prev = Image.new("RGB", (3 * 36 * 4 + 40, 2 * 36 * 4 + 30), "#ffffff")
    for row, (bg, fg) in enumerate([("#f2f2f4", (0, 0, 0)), ("#1f1f22", (255, 255, 255))]):
        for col, state in enumerate(("on", "off", "paused")):
            g = menubar_glyph(state)
            tile = Image.new("RGB", (36, 36), bg)
            tile.paste(Image.new("RGB", (36, 36), fg), (0, 0), g)
            prev.paste(tile.resize((144, 144), Image.NEAREST), (10 + col * 154, 10 + row * 154))
    prev.save(OUT / "menubar-preview.png")
    print(f"exported {name}: assets/AppIcon.icns, {SETTINGS_LOGO.relative_to(REPO)}, {MENUBAR.relative_to(REPO)}/menubar-*.png")


def main():
    if sys.argv[1:2] == ["--export"]:
        export(sys.argv[2])
        return
    names = sys.argv[1:] or list(VARIANTS)
    icons = {}
    for name in names:
        print(f"drawing {name}…", flush=True)
        icons[name] = finish(VARIANTS[name](), name)
    if len(icons) == len(VARIANTS):
        sheet(icons)


if __name__ == "__main__":
    main()
