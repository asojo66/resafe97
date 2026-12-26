"""Extracts the Director 5 "System - Win" palette from the game's projector.
  python export_palettes.py Safecracker/sc_eng.exe extracted/system_win.pal"""
import sys
from pathlib import Path
d, out = Path(sys.argv[1]).read_bytes(), Path(sys.argv[2])

ENTRY = lambda c: b"\0\0" + bytes(v for x in c for v in (x, x))   # padding + 16-bit-per-channel RGB
START = b"".join(ENTRY(bytes.fromhex(c)) for c in ("ffffff", "00ffff", "ff00ff"))
TAIL = bytes.fromhex("a6c8f0c0dcc0c0c0c0008080800080000080808000008000800000000000")

# The executable holds several similar tables (16 colours, D4 and D5): the right one ends in the D5 static colours.
o = d.find(START)
while o >= 0:
    win = b"".join(d[o + i * 8 + 2:o + i * 8 + 8:2] for i in range(256))
    if win.endswith(TAIL):
        break
    o = d.find(START, o + 8)
assert o >= 0, "System-Win palette not found"
print("System-Win palette at", hex(o))
out.write_bytes(win)
