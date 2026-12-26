"""Census of the Director movies: chunks and cast member types.
  python dir_survey.py extracted/movies"""
import collections, struct, sys
from pathlib import Path

TYPES = {1: "bitmap", 2: "filmloop", 3: "text", 4: "palette", 5: "picture", 6: "sound", 7: "button",
         8: "shape", 9: "movie", 10: "digitalvideo", 11: "script", 12: "rtf", 14: "transition", 15: "xtra"}

def chunks(d):
    le = d[:4] == b"XFIR"
    E = "<" if le else ">"
    def tag(o):
        t = d[o:o + 4]
        return (t[::-1] if le else t).decode("latin1")
    assert tag(0) == "RIFX", d[:4]
    # imap@12 -> mmap
    mm = struct.unpack_from(E + "I", d, 12 + 8 + 4)[0]
    assert tag(mm) == "mmap", tag(mm)
    hl, el, _mx, used = struct.unpack_from(E + "HHII", d, mm + 8)
    for i in range(used):
        o = mm + 8 + hl + i * el
        n, off = struct.unpack_from(E + "II", d, o + 4)
        t = tag(o)
        if t not in ("free", "junk", "RIFX"):
            yield i, t, d[off + 8:off + 8 + n]

if __name__ == "__main__":
    tot, mt = collections.Counter(), collections.Counter()
    for f in sorted(Path(sys.argv[1]).iterdir()):
        c, m = collections.Counter(), collections.Counter()
        for _, t, b in chunks(f.read_bytes()):
            c[t] += 1
            if t == "CASt" and len(b) >= 12:
                # D5: type(u32) infoLen(u32) dataLen(u32), always big-endian
                m[TYPES.get(struct.unpack_from(">I", b)[0], "?")] += 1
        tot += c; mt += m
        print(f"{f.name:22}", dict(m))
    print("\nCHUNKS", tot.most_common()); print("MEMBERS", mt.most_common())
