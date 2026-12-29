"""Extract the 1620 px preview from each CR3 sample into design/mockup/photos.local.js.

The output holds personal photos. It stays on this PC and is git-ignored.
Usage: python -I tools/mockup_photos.py C:/dev/photoeditor
"""
import base64
import glob
import json
import os
import struct
import sys

root = sys.argv[1]
out = []
for path in sorted(glob.glob(os.path.join(root, "samples", "*.cr3"))):
    with open(path, "rb") as f:
        d = f.read(8 << 20)
    i = d.find(b"PRVW")
    j = d.find(b"\xff\xd8\xff", i)
    size = struct.unpack(">I", d[j - 4 : j])[0]
    jpg = d[j : j + size]
    assert i > 0 and j - i < 64 and len(jpg) == size, path

    t = d.find(b"CMT1") + 4  # TIFF block with IFD0
    e = "<" if d[t : t + 2] == b"II" else ">"
    p = t + struct.unpack(e + "I", d[t + 4 : t + 8])[0]
    tags = {}
    for k in range(struct.unpack(e + "H", d[p : p + 2])[0]):
        q = p + 2 + 12 * k
        tag, typ, n = struct.unpack(e + "HHI", d[q : q + 8])
        if typ == 3 and n == 1:
            tags[tag] = struct.unpack(e + "H", d[q + 8 : q + 10])[0]
        elif typ == 2 and n > 4:
            o = t + struct.unpack(e + "I", d[q + 8 : q + 12])[0]
            tags[tag] = d[o : o + n].split(b"\0")[0].decode("ascii", "replace")
    name = os.path.basename(path)
    out.append({"name": name[:-4], "o": tags.get(0x112, 1), "W": tags.get(0x100), "H": tags.get(0x101),
                "jpg": base64.b64encode(jpg).decode()})
    print(name, tags.get(0x110), "orientation", tags.get(0x112), tags.get(0x100), "x", tags.get(0x101), len(jpg))

with open(os.path.join(root, "design", "mockup", "photos.local.js"), "w") as h:
    h.write("window.LOCAL_PHOTOS=" + json.dumps(out))
