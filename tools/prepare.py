"""Prepares everything the engine needs from the original files.

  python tools/prepare.py [--game Safecracker] [--out extracted] [--projectorrays PATH]

Creates  <out>/iso/MEDIA        contents of the CD
         <out>/movies           all the Director movies together (Rxx_NAME.DXR)
         <out>/decomp           decompiled Lingo, one folder per movie
         <out>/system_win.pal   Director's system palette
         <out>/rooms.json       room tables (only for the tools)
"""
import argparse, os, shutil, struct, subprocess, sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "tools"))
from iso9660 import Iso


def find(folder, name):
    """Finds a file by name, ignoring case."""
    return next((f for f in sorted(folder.rglob("*")) if f.is_file() and f.name.lower() == name.lower()), None)


def need(folder, name):
    return find(folder, name) or sys.exit(f"Cannot find {name} in {folder}")


def projector_rays(given, game):
    if given:
        return Path(given).resolve() if Path(given).is_file() else sys.exit(f"{given} does not exist")
    for folder in (ROOT / "tools", ROOT, game):
        for f in sorted(folder.glob("projectorrays*")) + sorted((folder / "SC_DATA").glob("projectorrays*")):
            if f.is_file() and f.suffix.lower() in ("", ".exe"):
                return f
    return shutil.which("projectorrays") or sys.exit(
        "Cannot find ProjectorRays. Download it from https://github.com/ProjectorRays/ProjectorRays "
        "and put it in tools/, or give its path with --projectorrays")


def copy_media(game, out):
    """Copies the MEDIA folder from an ISO image or from the CD itself."""
    media = next((d for d in game.iterdir() if d.is_dir() and d.name.upper() == "MEDIA"), None)
    if media:
        shutil.copytree(media, out / "MEDIA", dirs_exist_ok=True)
        return media
    for f in sorted(f for f in game.iterdir() if f.suffix.lower() == ".iso"):
        iso = Iso(f)
        files = [x for x in iso.walk() if x[0].upper().startswith("MEDIA/")]
        for path, lba, size in files:
            dst = (out / ("MEDIA/" + path[6:])).resolve()
            if not dst.is_relative_to(out):
                sys.exit(f"suspicious path in the image: {path}")
            dst.parent.mkdir(parents=True, exist_ok=True)
            dst.write_bytes(iso.read(lba, size))
        if files:
            return f
    sys.exit(f"Cannot find an .iso image of the CD or a MEDIA folder in {game}")


def projector_movie(exe):
    """Extracts the movie embedded in a Director projector for Windows.

    It is a regular XFIR file whose offsets count from the start of the .exe."""
    d, base = exe.read_bytes(), -1
    while (base := d.find(b"XFIR", base + 1)) >= 0:
        if d[base + 8:base + 12] == b"39VM":
            break
    else:
        sys.exit(f"{exe} does not contain any movie")
    m = bytearray(d[base:base + 8 + struct.unpack_from("<I", d, base + 4)[0]])

    def rebase(o):
        v, = struct.unpack_from("<I", m, o)
        if v >= base:
            struct.pack_into("<I", m, o, v - base)
    rebase(24)                                  # imap -> mmap
    mm, = struct.unpack_from("<I", m, 24)
    head, size, _, used = struct.unpack_from("<HHII", m, mm + 8)
    for i in range(used):
        rebase(mm + 8 + head + i * size + 8)
    return bytes(m)


def main():
    ap = argparse.ArgumentParser(description="Prepares the game data for the engine.")
    ap.add_argument("--game", default=ROOT / "Safecracker", type=Path, help="folder with your copy of the game")
    ap.add_argument("--out", default=ROOT / "extracted", type=Path, help="output folder")
    ap.add_argument("--projectorrays", help="path of the ProjectorRays decompiler")
    a = ap.parse_args()
    game, out = a.game.resolve(), a.out.resolve()
    if not game.is_dir():
        sys.exit(f"The game folder does not exist: {game}")
    rays = projector_rays(a.projectorrays, game)
    exe = need(game, "sc_eng.exe")
    main_files = [(need(game, n), n) for n in ("Main_eng.dxr", "Main_eng.cxt")]

    print("CD:", copy_media(game, out / "iso"))
    movies = out / "movies"
    movies.mkdir(parents=True, exist_ok=True)
    for src, name in main_files:
        shutil.copy(src, movies / name)
    (movies / "sc_eng.dxr").write_bytes(projector_movie(exe))
    for f in (out / "iso/MEDIA").rglob("*"):
        if f.suffix.upper() in (".DXR", ".CXT"):
            # a mounted CD may show its names in lower case, and the engine expects upper case
            shutil.copy(f, movies / f"{f.parent.name}_{f.name}".upper())

    def decompile(movie):
        # Main_eng exists both as a movie and as a cast: the cast goes to Main_eng_cxt
        d = out / "decomp" / (movie.stem + ("_cxt" if movie.suffix.lower() == ".cxt" else ""))
        d.mkdir(parents=True, exist_ok=True)
        tmp = d / ("in_" + movie.name)
        shutil.copy(movie, tmp)
        r = subprocess.run([str(rays), "decompile", tmp.name, "--dump-scripts"], cwd=d, capture_output=True)
        tmp.unlink()
        return movie.name, r.returncode, len(list(d.rglob("*.ls")))

    with ThreadPoolExecutor(min(6, os.cpu_count() or 1)) as ex:
        res = list(ex.map(decompile, sorted(movies.iterdir())))
    for name, code, _ in res:
        if code:
            print(f"warning: ProjectorRays returned {code} for {name}")
    print(len(res), "movies,", sum(r[2] for r in res), "scripts")
    for tool, args in (("export_palettes.py", (exe, out / "system_win.pal")), ("export_rooms.py", (out / "decomp/Main_eng", out / "rooms.json"))):
        subprocess.run([sys.executable, str(ROOT / "tools" / tool), *map(str, args)], check=True)


if __name__ == "__main__":
    main()
