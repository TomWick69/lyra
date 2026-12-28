#!/usr/bin/env python3
"""Pack the Phosphor (MIT) fill icons Lyra uses into assets/icons/icons.txt.

usage: build_icons.py <dir with *-fill.svg>
"""
import re, sys, pathlib
src = pathlib.Path(sys.argv[1]); root = pathlib.Path(__file__).resolve().parent.parent / "assets/icons"
names = set()
for line in (root / "words.txt").read_text(encoding="utf-8").splitlines():
    if line and not line.startswith("#"):
        names.add(line.split(":")[0].strip().lstrip("/"))
names |= set("""user shuffle rewind fast-forward play pause skip-back skip-forward repeat repeat-once palette waveform lightbulb
gear-six monitor monitor-play text-aa squares-four caret-left caret-right caret-down caret-up x minus plus magnifying-glass power
lock lock-simple keyboard music-notes spotify-logo apple-logo check warning arrow-counter-clockwise folder-open info eyedropper
sliders-horizontal translate chat-circle-text bank currency-dollar map-pin navigation-arrow bell corners-out corners-in
arrow-square-out sparkle moon battery-high wifi-high cell-signal-full clock heart user-circle timer cursor-text quotes star
magic-wand hand-tap screencast microphone-stage speaker-high globe-simple app-window""".split())
out = []
for n in sorted(names):
    p = src / f"{n}-fill.svg"
    if not p.exists():
        sys.exit(f"missing icon: {n}")
    out.append(n + "\t" + " ".join(re.findall(r'<path d="([^"]+)"', p.read_text())))
(root / "icons.txt").write_text("\n".join(out) + "\n")
print(len(out), "icons", (root / "icons.txt").stat().st_size, "bytes")
