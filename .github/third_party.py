"""Prints the licenses of the libraries inside the program: most of them must travel with it.

  python .github/third_party.py TARGET..."""
import json, pathlib, subprocess, sys

sys.stdout.reconfigure(encoding="utf-8")
packages = {}
for target in sys.argv[1:]:
    r = subprocess.run(["cargo", "metadata", "--format-version", "1", "--locked", "--manifest-path", "engine/Cargo.toml", "--filter-platform", target], capture_output=True, check=True)
    meta = json.loads(r.stdout)
    used = {n["id"] for n in meta["resolve"]["nodes"]}
    packages.update({p["id"]: p for p in meta["packages"] if p["id"] in used and p["source"]})

print("ReSafe97 contains these libraries, each under its own license.")
for p in sorted(packages.values(), key=lambda p: (p["name"], p["version"])):
    print(f"\n{'=' * 80}\n{p['name']} {p['version']}: {p['license'] or 'see below'}\n{p['repository'] or ''}\n{'=' * 80}")
    folder = pathlib.Path(p["manifest_path"]).parent
    for f in sorted(folder.iterdir()):
        if f.is_file() and f.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "UNLICENSE")):
            print(f"\n--- {f.name}\n\n{f.read_text(encoding='utf-8', errors='replace').strip()}")
