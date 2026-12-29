"""Collects the licence texts of all libraries in Tone into one file.

Usage: python tools/licences.py <output file>
"""
import json, os, subprocess, sys

meta = json.loads(subprocess.check_output(["cargo", "metadata", "--format-version", "1", "--locked"]))
out = ["Tone uses these libraries. Their source code is at https://crates.io.",
       "The source code of Tone is at https://github.com/AidanInceer/tone.",
       "Lens data: Lensfun contributors, CC BY-SA 3.0, https://lensfun.github.io.", ""]
texts = {}
for p in sorted((p for p in meta["packages"] if p["source"]), key=lambda p: p["name"]):
    out.append(f'{p["name"]} {p["version"]}: {p["license"] or "see its licence file"}')
    folder = os.path.dirname(p["manifest_path"])
    for f in sorted(os.listdir(folder)):
        if f.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")) and os.path.isfile(os.path.join(folder, f)):
            with open(os.path.join(folder, f), encoding="utf-8", errors="replace") as t:
                texts.setdefault(t.read().strip(), []).append(p["name"])
for t, names in texts.items():
    out += ["", "=" * 80, "For: " + ", ".join(sorted(set(names))), "", t]
with open(sys.argv[1], "w", encoding="utf-8") as f:
    f.write("\n".join(out) + "\n")
