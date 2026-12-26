"""Converts the initSceneRxx handlers (decompiled Lingo) into rooms.json.
  python export_rooms.py extracted/decomp/Main_eng extracted/rooms.json"""
import json, re, sys
from pathlib import Path

def num(v):
    v = v.strip()
    if v == "EMPTY": return None
    if v.startswith('"'):
        s = v[1:-1]
        return int(s) if s.isdigit() else s
    f = float(v)
    return int(f) if f == int(f) else f

rooms = {}
for f in sorted(Path(sys.argv[1]).glob("*.ls")):
    src = f.read_text("latin1").replace("\r", "\n")
    for m in re.finditer(r"^on initScene(R\d+)\n(.*?)^end$", src, re.S | re.M):
        name, body = m.groups()
        g = lambda k: re.search(rf"set {k} to (.*)", body)
        amb_ex, sign_ex = g("gAmbientExeptions"), g("gSignExeptions")
        room = {
            "ambient": num(g("gAmbient").group(1)),
            "sign": num(g("gSign").group(1)),
            "ambient_exceptions": {k: v for k, v in re.findall(r'(\d+): "([^"]*)"', amb_ex.group(1))} if amb_ex else {},
            "sign_exceptions": re.findall(r'"([^"]*)"', sign_ex.group(1)) if sign_ex else [],
            "hotspots": {},
        }
        for hid, props in re.findall(r"set hotSpot(\d+) to \[(.*)\]", body):
            p = {k.lower(): num(v) for k, v in re.findall(r'#(\w+): ("[^"]*"|[^,]+)', props)}
            room["hotspots"][hid] = {k: p.get(k) for k in ("script", "filename", "node", "hpan", "vpan", "zoom", "sound", "btn")}
        if name in rooms: print("warning: duplicate", name, f.name, len(room["hotspots"]), "vs", len(rooms[name]["hotspots"]))
        rooms[name] = room
Path(sys.argv[2]).write_text(json.dumps(rooms, indent=1, ensure_ascii=False), "utf-8")
print(len(rooms), "rooms,", sum(len(r["hotspots"]) for r in rooms.values()), "hotspots")
