# File formats

What you need to know to read Safecracker's data without Director or QuickTime. It only covers what the game uses and what has been
checked against its files; it is not a complete specification.

- [Director 5 container](#director-5-container)
- [Cast members](#cast-members)
- [Pictures and palettes](#pictures-and-palettes)
- [Texts](#texts)
- [Score and labels](#score-and-labels)
- [Projector](#projector)
- [QuickTime VR 1.0 panoramas](#quicktime-vr-10-panoramas)
- [Turnable objects](#turnable-objects)
- [Video](#video)
- [Sound](#sound)
- [References](#references)

In the tables, `u16`, `i16`, `u32` and `i32` are unsigned and signed integers. Everything is **big-endian** unless stated otherwise.
`16.16` is a fixed-point number: an `i32` divided by 65536.

## Director 5 container

Code: `Dir::parse` in `director.rs`. Extensions `.DXR` (protected movie) and `.CXT` (protected cast library).

The file is divided into chunks with a four-letter tag. It starts with `RIFX` if it is big-endian or `XFIR` if it is little-endian. In
the second case, which is the one in this game, the tags are reversed too: `pami` is `imap`.

| Offset | Contents |
|---|---|
| 0 | `RIFX` or `XFIR` |
| 4 | size |
| 8 | type: `MV93` for movies |
| 12 | `imap` chunk; the position of `mmap` is at 24 |

**`mmap`** is the index of all the chunks. After the 8 bytes of tag and size:

| Field | Type | Meaning |
|---|---|---|
| 0 | u16 | header size |
| 2 | u16 | size of each entry |
| 4 | u32 | entries allocated |
| 8 | u32 | entries in use |

Each entry starts with tag, size and position, 4 bytes each. The position points to the chunk's tag, so the data starts 8 bytes later.
The entry number is the chunk's identifier.

> [!NOTE]
> The byte order of the container only affects `imap`, `mmap` and `KEY*`. The contents of the other chunks are always big-endian.

**`KEY*`** relates chunks to each other. From byte 12 there are entries with three fields: child chunk, owner chunk and tag. This is
how to find, for instance, the `BITD` with a member's pixels.

**`MCsL`** lists the movie's cast libraries, with name, path, first member number and identifier. **`CAS*`** is the member list of a
library: one `u32` per position, holding the corresponding `CASt` chunk or 0 if it is empty.

## Cast members

Each `CASt` has a 12-byte header and two areas:

| Field | Type | Meaning |
|---|---|---|
| 0 | u32 | member type |
| 4 | u32 | size of the information area |
| 8 | u32 | size of the type-specific area |

The information area contains a list of texts: number 1 is the name; 2 and 3 are the folder and the name of the linked file.

| Type | Member | Data chunk |
|---|---|---|
| 1 | picture | `BITD` |
| 3 | text field | `STXT` |
| 6 | sound | `snd `, or a linked file |
| 7 | button | `STXT` |
| 8 | shape | none |
| 10 | video | linked file |
| 11 | script | `Lscr`, bytecode |
| 12 | rich text | `RTE2` |
| 14 | transition | none |

## Pictures and palettes

Type-specific area of a picture:

| Field | Type | Meaning |
|---|---|---|
| 0 | u16 | bytes per row; the high bit must be removed |
| 2, 4, 6, 8 | i16 | rectangle: top, left, bottom, right |
| 18, 20 | i16 | registration point: Y, X |
| 23 | u8 | bits per pixel: 1, 4, 8, 16 or 32 |
| 26 | i16 | palette |

The pixels (`BITD`) are compressed with **PackBits**, unless the chunk is already as large as the uncompressed picture. The byte order
of 16 and 32-bit pictures depends on that:

- **Uncompressed**: one pixel after another, as `xRRRRRGG GGGBBBBB` or `ARGB`.
- **Compressed**: in planes within each row; all the high bytes first and then the low ones, or A, R, G and B.

In 1-bit pictures, 1 is black.

A positive palette is the number of a member with a `CLUT` chunk (6-byte entries, one `u16` per component). A value of -100 or lower is
the "System - Win" palette, which travels inside `sc_eng.exe`; `tools/export_palettes.py` extracts it. All other cases use
"System - Mac", which can be computed: a cube of 6x6x6 colours, four ramps of 10, and black.

## Texts

**`STXT`** stores the length of the text at byte 4 and the text from byte 12. It is followed by a list of styles with line height, size,
bold and colour. The engine applies the first one to the whole field.

**`RTE2`** is text already drawn with smooth edges: width, height and bits per pixel, followed by the opacity levels of each row. The
value 0 and the maximum value are followed by a repeat count, and the byte `0x1F` changes the colour.

## Score and labels

**`VWSC`** is the timeline. Header: size (u32 at 0), start of the data (u32 at 4), bytes per record (u16 at 14, always 24) and number of
records (u16 at 16).

Each frame only stores the **differences** from the previous one: its size in bytes and a series of patches with length, position and
data, applied over the same memory.

The first two records are the special channels:

| Field | Meaning |
|---|---|
| 0, 2 | frame script: library, member |
| 4, 6 and 8, 10 | sounds 1 and 2 |
| 12, 14 | transition |
| 21 | tempo |

The transition is a cast member whose data are: 0, step size, type (Director's number, 1 to 52), flags (bit 0: the whole stage instead
of only what changes) and duration in milliseconds (u16).

From the third one on there is one per sprite:

| Field | Type | Meaning |
|---|---|---|
| 0 | u8 | type |
| 1 | u8 | ink in the low 6 bits; `0x40` means it leaves trails and `0x80` that it is stretched |
| 2, 4 | u16 | member: library, number |
| 6, 8 | u16 | script: library, number |
| 10, 11 | u8 | foreground and background colours |
| 12, 14 | i16 | position: Y, X |
| 16, 18 | u16 | height, width |

The **tempo** is 1 to 120 for frames per second, 128 to wait for a click, and 162 or more for a pause of `256 - value` seconds. The
initial frame rate is in `VWCF`, at byte 54.

**`VWLB`** contains the frame labels: a table with frame number and text position, followed by the texts.

## Projector

`sc_eng.exe` is an executable with two `XFIR` files at the end. The one of type `APPL` is the container and the one of type `MV93` is
the start-up movie. To extract it, copy its bytes and **subtract its position** from the addresses in `imap` and `mmap`, which count
from the start of the executable. `projector_movie` in `tools/prepare.py` does this.

## QuickTime VR 1.0 panoramas

Code: `pano.rs`. This is Apple's 1995 format, different from QTVR 2.0. Each `Rxx.MOV` contains a room with several nodes.

| Track | Contents |
|---|---|
| `STpn` | description of the panorama; **one sample per node** |
| `cvid` video (Cinepak) | the picture, in tiles |
| `smc ` video (Apple Graphics) | the hotspots, in 8-bit tiles |

The `stsd` entry of the `STpn` track describes the geometry. Offsets from the start of the entry:

| Field | Type | Meaning |
|---|---|---|
| 20 | u32 | identifier of the picture track |
| 52 | u32 | identifier of the hotspot track |
| 100, 104 | 16.16 | vertical limits: upper, lower |
| 116, 120 | u32 | size of the stored picture |
| 124 | u32 | number of tiles |

In Safecracker they are all the same: 1920x592 pixels in 24 tiles of 592x80, with limits of ±42.5 degrees.

**The picture is rotated** 90 degrees counterclockwise. Tile 0 is the right edge of the picture once it is upright.

**The hotspots are another picture** of the same size, in which the value of each pixel is the hotspot number, or 0 if there is none.

**The horizontal angle grows to the left**:

```
x = (360 - pan) / 360 * 1920
```

### Sample of a node

It contains atoms in the usual format, size and type.

`pHdr`: node number (u32 at 0) and initial view (three 16.16 values from 4: horizontal, vertical and field of view).

`pHot`: number of hotspots (u16 at 2) and, from 4, entries of 56 bytes:

| Field | Type | Meaning |
|---|---|---|
| 0 | u16 | hotspot number |
| 4 | 4 letters | type: `link`, `cnod`, `cmov`, `anim`, `navg`, `stil`, `soun` or `undf` |
| 8 | u32 | link number, for `link` |
| 24 to 30 | u16 | rectangle: top, left, bottom, right; with X mirrored |

`pLnk`: links to other nodes, with the same list structure:

| Field | Type | Meaning |
|---|---|---|
| 0 | u16 | link number |
| 12 | u32 | target node |
| 28 | 16.16 x 3 | view on arrival |

`link` is a QTVR type. The game gives a meaning to the others, explained in
[Inside the original game](ORIGINAL_GAME.md#what-happens-on-a-click).

## Turnable objects

They are videos whose frames form a grid: columns are horizontal angles and rows are vertical ones. The metadata follows the letters
`NAVG`. Offsets from the byte after them:

| Field | Type | Meaning |
|---|---|---|
| 2, 4 | u16 | columns, rows |
| 16 | 16.16 | field of view |
| 20, 24 | 16.16 | horizontal angle: first, last |
| 28, 32 | 16.16 | vertical angle: last, first |
| 36, 40 | 16.16 | initial position |

## Video

Regular `.MOV` files use QuickTime's atom structure: `moov`, with one `trak` per track and its sample tables in `stbl`. `mov.rs` reads
the ones it needs: `stsd`, `stsz`, `stco`, `stsc`, `stts`, `stss` and the edits in `elst`.

| Codec | Name | Use | Code |
|---|---|---|---|
| `cvid` | Cinepak | panoramas and most videos | `cinepak.rs` |
| `rpza` | Apple Video | objects | `video.rs` |
| `rle ` | Apple Animation | some objects | `video.rs` |
| `jpeg` | Photo JPEG | some videos | `video.rs`, with `jpeg-decoder` |
| `smc ` | Apple Graphics | hotspots | `smc.rs` |

## Sound

| Format | Where |
|---|---|
| PCM WAV | most of the `.AIF` files; the extension is misleading |
| AIFF and AIFC | a few `.AIF` files, some with `ima4` compression |
| `snd ` | sounds inside the Director movies; 8 or 16-bit PCM |
| `ima4` | also in video soundtracks: blocks of 34 bytes with 64 samples per channel |

The format must be recognised by its contents, `RIFF` or `FORM`, not by the file name.

## References

- [ProjectorRays](https://github.com/ProjectorRays/ProjectorRays), a Lingo decompiler.
- [Shockwave (Director)](http://fileformats.archiveteam.org/wiki/Shockwave_%28Director%29) in the Archive Team wiki.
- [Schockabsorber](https://github.com/eriksoe/Schockabsorber), another implementation of the Director formats.
- [Question about Director files](https://reverseengineering.stackexchange.com/questions/14089) on Reverse Engineering.
