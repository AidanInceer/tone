"""Draws the Tone logo: a circle, half light and half dark, with a T that changes sides in the middle.

Writes icon.ico and icon.png for the app, and SVG files in design/logo.
theme.rs (logo) draws the same shape in the app.
"""
import math, os, struct, zlib
INK, BACK = (0xF0, 0xF0, 0xF0), (0x1A, 0x1A, 0x1A)

def tee(n=None):
    # Half width of the bar, half width of the stem, top, bottom, height of the bar. Whole pixels for a sharp icon.
    v = (13.3, 5.2, 19.5, 46, 8)
    return tuple(round(x * n / 64) * 64 / n for x in v) if n else v

def png(n):
    # Small icons get a larger circle and a thicker line, so that they stay clear.
    radius, w = (24, 5) if n <= 16 else (23, 4.5) if n <= 24 else (22, 4) if n <= 48 else (21, 3.5)
    s, rows = 6, []
    wide, stem, top, bottom, bar = tee(n)
    for y in range(n):
        row = bytearray(b"\0")
        for x in range(n):
            light = hit = 0
            for i in range(s * s):
                u, v = (x + (i % s + .5) / s) * 64 / n, (y + (i // s + .5) / s) * 64 / n
                if math.hypot(max(15 - u, u - 49, 0), max(15 - v, v - 49, 0)) > 15: continue
                hit += 1
                d = math.hypot(u - 32, v - 32)
                half = d <= radius + w / 2 and (u >= 32 or d >= radius - w / 2)
                a = abs(u - 32)
                t = a <= wide and top <= v <= top + bar or a <= stem and top <= v <= bottom
                light += half != t
            f = light / hit if hit else 0
            row += bytes([round(b + (a - b) * f) if hit else 0 for a, b in zip(INK, BACK)] + [hit * 255 // (s * s)])
        rows.append(bytes(row))
    ch = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0)) + ch(b"IDAT", zlib.compress(b"".join(rows), 9)) + ch(b"IEND", b"")

def svg(ink, back):
    box = f'<rect width="64" height="64" rx="15" fill="{back}"/>' if back else ""
    wide, stem, top, bottom, bar = tee()
    f = lambda v: f"{v:g}"
    # One side of the T, from the middle to the outside and back.
    side = lambda k: f"M32 {f(top)}H{f(32 + k * wide)}V{f(top + bar)}H{f(32 + k * stem)}V{f(bottom)}H32z"
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{box}'
            f'<circle cx="32" cy="32" r="21" fill="none" stroke="{ink}" stroke-width="3.5"/>'
            f'<path d="M32 9.25a22.75 22.75 0 0 1 0 45.5z{side(1)}" fill="{ink}" fill-rule="evenodd"/>'
            f'<path d="{side(-1)}" fill="{ink}"/></svg>\n')

if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__)); out = os.path.join(here, "..", "..", "design", "logo")
    sizes = [16, 24, 32, 48, 64, 256]; data = [png(n) for n in sizes]; at = 6 + 16 * len(sizes); head = struct.pack("<HHH", 0, 1, len(sizes))
    for n, d in zip(sizes, data): head += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(d), at); at += len(d)
    open(os.path.join(here, "icon.ico"), "wb").write(head + b"".join(data)); open(os.path.join(here, "icon.png"), "wb").write(data[-1])
    for name, ink, back in [("tone.svg", "#f0f0f0", "#1a1a1a"), ("tone-on-dark.svg", "#f0f0f0", ""), ("tone-on-light.svg", "#202020", "")]: open(os.path.join(out, name), "w").write(svg(ink, back))
    for n, d in zip(sizes, data): open(os.path.join(out, f"tone-{n}.png"), "wb").write(d)
