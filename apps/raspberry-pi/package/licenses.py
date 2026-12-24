"""Collects the licenses of the Rust libraries that are built into the app: licenses.py < cargo-metadata.json"""
import json, pathlib, sys

data = json.load(sys.stdin)
used = {n["id"] for n in data["resolve"]["nodes"]}
texts: dict[str, list[str]] = {}
for p in sorted(data["packages"], key=lambda p: p["name"]):
    if p["id"] not in used or not p["source"]:
        continue
    name = f'{p["name"]} {p["version"]} ({p["license"] or "see below"})'
    folder = pathlib.Path(p["manifest_path"]).parent
    files = [f for f in sorted(folder.iterdir()) if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "NOTICE", "UNLICENSE"))]
    for text in [f.read_text(errors="replace").strip() for f in files] or ["This library came without the text of its license."]:
        texts.setdefault(text, []).append(name)
print("Post Timetable for Raspberry Pi contains these libraries. Each keeps its own license.")
for text, names in texts.items():
    print("\n" + "=" * 78 + "\n" + "\n".join(dict.fromkeys(names)) + "\n" + "-" * 78 + "\n" + text)
