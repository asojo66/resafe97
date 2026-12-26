"""Minimal ISO9660/Joliet reader: lists or extracts files.

  python iso9660.py game.iso            -> list (size, sector, path)
  python iso9660.py game.iso output/    -> extract everything
"""
import struct
import sys
from pathlib import Path

SECTOR = 2048


class Iso:
    def __init__(self, path):
        self.f = open(path, "rb")
        self.root, self.joliet = None, False
        for s in range(16, 64):
            v = self.read(s, SECTOR)
            if v[1:6] != b"CD001" or v[0] == 255:
                break
            if v[0] == 1 and self.root is None:
                self.root = v[156:190]
            if v[0] == 2 and v[88:91] in (b"%/@", b"%/C", b"%/E"):
                self.root, self.joliet = v[156:190], True
        if self.root is None:
            raise ValueError("no es ISO9660")

    def read(self, lba, n):
        self.f.seek(lba * SECTOR)
        return self.f.read(n)

    def walk(self, ent=None, path=""):
        ent = ent or self.root
        lba, size = struct.unpack_from("<I", ent, 2)[0], struct.unpack_from("<I", ent, 10)[0]
        d, i = self.read(lba, size), 0
        while i < size:
            n = d[i]
            if n == 0:
                i = (i // SECTOR + 1) * SECTOR
                continue
            e, i = d[i:i + n], i + n
            name = e[33:33 + e[32]]
            if name in (b"\0", b"\1"):
                continue
            name = name.decode("utf-16-be" if self.joliet else "latin1").split(";")[0]
            if e[25] & 2:
                yield from self.walk(e, path + name + "/")
            else:
                yield path + name, struct.unpack_from("<I", e, 2)[0], struct.unpack_from("<I", e, 10)[0]


def main():
    iso = Iso(sys.argv[1])
    out = Path(sys.argv[2]).resolve() if len(sys.argv) > 2 else None
    for path, lba, size in iso.walk():
        if out is None:
            print(size, lba, path)
            continue
        dst = (out / path).resolve()
        if not dst.is_relative_to(out):
            raise ValueError(f"suspicious path: {path}")
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_bytes(iso.read(lba, size))


if __name__ == "__main__":
    main()
