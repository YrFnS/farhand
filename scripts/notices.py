#!/usr/bin/env python3
"""Collects the licences of everything that goes into the downloads.

    python scripts/notices.py <file> [<title>=<licence file> ...]

The named files are for what cargo doesn't know, such as FFmpeg's parts.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

BUILDS = [
    ("farhand-desktop", "x86_64-pc-windows-msvc"),
    ("farhand-desktop", "x86_64-unknown-linux-gnu"),
    ("farhand-android", "aarch64-linux-android"),
]
TEXTS = re.compile(r"(licen[sc]e|copying|notice|unlicense|copyright)", re.IGNORECASE)


def linked(metadata, root):
    """What `root` is linked with: no build tools and no test helpers."""
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    packages = {package["id"]: package for package in metadata["packages"]}
    todo = [key for key, package in packages.items() if package["name"] == root]
    assert len(todo) == 1, root
    seen = set()
    while todo:
        key = todo.pop()
        if key in seen:
            continue
        seen.add(key)
        for dep in nodes[key]["deps"]:
            if any(kind["kind"] is None for kind in dep["dep_kinds"]):
                todo.append(dep["pkg"])
    return [packages[key] for key in seen if packages[key]["source"]]


def texts(package):
    folder = Path(package["manifest_path"]).parent
    files = [file for file in folder.iterdir() if TEXTS.search(file.name)]
    inside = [file for each in files if each.is_dir() for file in each.iterdir()]
    return [
        file.read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
        for file in sorted(files + inside)
        if file.is_file() and file.suffix not in (".rs", ".py")
    ]


def main():
    target, *extra = sys.argv[1:]
    found = {}
    for root, triple in BUILDS:
        answer = subprocess.run(
            ["cargo", "metadata", "--locked", "--format-version", "1", "--filter-platform", triple],
            check=True, stdout=subprocess.PIPE,
        )
        for package in linked(json.loads(answer.stdout), root):
            found[(package["name"], package["version"])] = package

    listing, by_text, silent = [], {}, []
    for (name, version), package in sorted(found.items()):
        title = f"{name} {version}"
        listing.append(f"{title}: {package['license'] or 'see its text'} {package['repository'] or ''}".rstrip())
        own = texts(package)
        for text in own:
            by_text.setdefault(text, []).append(title)
        if not own:
            silent.append(title)
    for each in extra:
        title, file = each.split("=", 1)
        text = Path(file).read_text(encoding="utf-8", errors="replace").replace("\r\n", "\n").strip()
        listing.append(title)
        by_text.setdefault(text, []).append(title)

    line = "=" * 78
    parts = ["What farhand's downloads contain besides farhand, and under which licences.", "\n".join(listing)]
    parts += [f"{line}\n{', '.join(titles)}\n{line}\n\n{text}" for text, titles in by_text.items()]
    Path(target).write_text("\n\n".join(parts) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(listing)} parts, {len(by_text)} texts. Without a text of their own: {', '.join(silent) or 'none'}")


if __name__ == "__main__":
    main()
