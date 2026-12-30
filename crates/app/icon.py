"""Draws the Tone logo: a circle, one side dark and one side light.

Writes icon.ico and icon.png for the app, and SVG files in design/logo.
theme.rs (logo) draws the same shape in the app.
"""
import math, os, struct, zlib
INK, BACK, EDGE = (0xF0, 0xF0, 0xF0), (0x1A, 0x1A, 0x1A), (0x3A, 0x3A, 0x3A)
# On a field of 64 x 64. The circle fills the icon, as other round icons do. The light ring shows the dark side
# on a dark taskbar, and the thin dark edge shows the light side on a light one.
OUTER, RING = 31.6, 30.8

def png(n):
    # Small icons get a thicker ring, so that it stays clear.
    w = 5.4 if n <= 24 else 4.8 if n <= 48 else 4.2
    s, rows = 8, []
    for y in range(n):
        row = bytearray(b"\0")
        for x in range(n):
            sum_, hit = [0, 0, 0], 0
            for i in range(s * s):
                u, v = (x + (i % s + .5) / s) * 64 / n, (y + (i // s + .5) / s) * 64 / n
                d = math.hypot(u - 32, v - 32)
                if d > OUTER: continue
                hit += 1
                c = EDGE if d > RING else INK if u >= 32 or d >= RING - w else BACK
                for k in range(3): sum_[k] += c[k]
            row += bytes([round(v / hit) if hit else 0 for v in sum_] + [hit * 255 // (s * s)])
        rows.append(bytes(row))
    ch = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    return b"\x89PNG\r\n\x1a\n" + ch(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0)) + ch(b"IDAT", zlib.compress(b"".join(rows), 9)) + ch(b"IEND", b"")

def svg(ink, back):
    disc = f'<circle cx="32" cy="32" r="{OUTER}" fill="#3a3a3a"/><circle cx="32" cy="32" r="{RING}" fill="{back}"/>' if back else ""
    return (f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64">{disc}'
            f'<circle cx="32" cy="32" r="{RING - 2.1:g}" fill="none" stroke="{ink}" stroke-width="4.2"/>'
            f'<path d="M32 {32 - RING:g}a{RING} {RING} 0 0 1 0 {2 * RING:g}z" fill="{ink}"/></svg>\n')

if __name__ == "__main__":
    here = os.path.dirname(os.path.abspath(__file__)); out = os.path.join(here, "..", "..", "design", "logo")
    sizes = [16, 20, 24, 32, 40, 48, 64, 256]; data = [png(n) for n in sizes]; at = 6 + 16 * len(sizes); head = struct.pack("<HHH", 0, 1, len(sizes))
    for n, d in zip(sizes, data): head += struct.pack("<BBBBHHII", n % 256, n % 256, 0, 0, 1, 32, len(d), at); at += len(d)
    open(os.path.join(here, "icon.ico"), "wb").write(head + b"".join(data)); open(os.path.join(here, "icon.png"), "wb").write(data[-1])
    for name, ink, back in [("tone.svg", "#f0f0f0", "#1a1a1a"), ("tone-on-dark.svg", "#f0f0f0", ""), ("tone-on-light.svg", "#202020", "")]: open(os.path.join(out, name), "w", newline="\n").write(svg(ink, back))
    for n, d in zip(sizes, data):
        if n not in (20, 40): open(os.path.join(out, f"tone-{n}.png"), "wb").write(d)
