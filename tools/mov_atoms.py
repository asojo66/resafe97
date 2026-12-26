"""Dumps the QuickTime atom tree of a .MOV (debugging)."""
import struct, sys
CONT = {b"moov", b"trak", b"mdia", b"minf", b"stbl", b"dinf", b"edts", b"udta", b"gmhd", b"tref", b"clip"}

def dump(d, a, b, ind=0, maxd=99):
    while a + 8 <= b:
        n, t = struct.unpack_from(">I4s", d, a)
        if n == 1:
            n = struct.unpack_from(">Q", d, a + 8)[0]
        if n == 0:
            n = b - a
        if n < 8:
            break
        body = d[a + 8:min(a + n, a + 8 + 64)]
        print("  " * ind + f"{t!r} @{a} size={n}", "" if t in CONT else body[:48].hex() + "  " + repr(body[:48])[2:-1])
        if t in CONT:
            dump(d, a + 8, min(a + n, b), ind + 1)
        a += n

if __name__ == "__main__":
    d = open(sys.argv[1], "rb").read()
    dump(d, 0, len(d))
