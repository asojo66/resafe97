<img src="engine/assets/icon.svg" width="96" alt="ReSafe97 icon">

# ReSafe97

A Rust engine that lets you play **Safecracker** (Daydream Software, 1997) on a modern PC.

The original is a first-person adventure built with Macromedia Director 5 and QuickTime VR 1.0, and it no longer runs properly on
current versions of Windows. ReSafe97 does not rewrite the game: it **interprets the original scripts** (written in Lingo) and plays
the original movies, panoramas, videos and sounds with new code.

> [!IMPORTANT]
> This repository **contains no game files**: no pictures, sounds, scripts or data tables. You need your own copy of the game.
> ReSafe97 is an unofficial project, not affiliated with the rights holders of Safecracker.

## Installing

You need the English version of Safecracker for Windows: the CD (or an image of it) and the installed files.

1. Download the package for your system from the [releases page](https://github.com/asojo66/resafe97/releases) and extract it to a
   folder where you can write.
2. Create a `Safecracker/` folder inside it, next to the program, and copy these files into it:

   | File | Comes from |
   |---|---|
   | an `.iso` image of the CD, or its `MEDIA` folder | the CD |
   | `sc_eng.exe` | the installation |
   | `SC_DATA/Main_eng.dxr` and `SC_DATA/Main_eng.cxt` | the installation |

3. Get [ProjectorRays](https://github.com/ProjectorRays/ProjectorRays), the Lingo decompiler, and put its executable in `tools/`.
   Version 0.1.0 is the one that has been tested. Its authors only publish a program for Windows; on Linux and macOS you have to
   build it from source.
4. With [Python](https://www.python.org) 3.9 or later, run this from that folder (`python3` on Linux and macOS):

   ```
   python tools/prepare.py
   ```

This creates `extracted/` (about 800 MB) with everything the engine uses. It should report `61 movies, 1507 scripts`.
The warning about `MEDIA_DUMMY.CXT` is expected. Use `--game`, `--out` and `--projectorrays` for other paths.

`extracted/` is the same on every system, so you can also create it on a Windows computer and copy it.

## Playing

Open `resafe97.exe`, or `./resafe97` on Linux and macOS. The program looks for the `extracted/` folder in the current directory, next to
the executable and in their parent folders; you can also pass its path as the first argument.

| System | Notes |
|---|---|
| Windows 10 or 11, 64-bit | the program is not signed: if SmartScreen appears, choose *More info* and *Run anyway* |
| Linux, 64-bit | needs X11 or XWayland, `libwayland-client`, ALSA and a font such as Liberation Sans or DejaVu Sans; the dialogs use the desktop portal and `zenity` |
| macOS 11 or later | the program is not signed: run `xattr -d com.apple.quarantine resafe97` once before opening it |

Only the Windows version has been played so far. The other two are built and started automatically, and reports are welcome.

| Control | Action |
|---|---|
| Drag, or arrow keys | look around |
| Click | move, open, take, use |
| Wheel, or Shift / Ctrl | zoom in / out; the zoom is kept when you move |
| Esc | skip the intro |
| MENU button | save, load, pause and quit |
| Ctrl + S / O / P / Q | save, load, pause and quit, only while exploring |

Games are saved in `saves/` by default. Anything missing or unsupported is written to `resafe97.log` when the program closes.

## Building

You need [Rust](https://rustup.rs). On Linux, also the ALSA and Wayland headers (`libasound2-dev` and `libwayland-dev` on Debian and
Ubuntu). Prepare the data as explained above, with `Safecracker/` at the root of the repository, and run:

```
cd engine
cargo run --release
```

## Status

The intro, menu, exploration, inventory, documents, saving and loading, time limit, ending and credits all work. All 56 puzzles open
and survive automated tests with random clicks.

Not confirmed yet:

- A complete playthrough from start to finish.
- That the solution of every puzzle works; only a few have been solved.
- Other editions and languages: only the English one has been tested.

## Repository layout

| Path | Contents |
|---|---|
| `engine/src/` | the engine: file formats, Lingo interpreter and player |
| `engine/src/bin/` | inspection tools and bulk tests |
| `engine/assets/` | the program's icon, drawn for this project |
| `engine/tests/` | automated games that check the real thing |
| `tools/` | Python scripts that extract and prepare the data |
| `.github/` | automatic builds and releases |

## Documentation

| Document | Read it to |
|---|---|
| [How the engine works](docs/ARCHITECTURE.md) | understand the code in this repository |
| [Inside the original game](docs/ORIGINAL_GAME.md) | see how Safecracker was programmed: rooms, puzzles, inventory, saved games |
| [File formats](docs/FORMATS.md) | parse Director 5, QuickTime VR 1.0, video and sound |
| [Development guide](docs/DEVELOPMENT.md) | test, debug and add features |

If this is your first visit, start with *Inside the original game* and continue with *How the engine works*.

## License

ReSafe97 is free software under the [GNU General Public License](LICENSE), version 3 or any later version. You may use, study, change
and share it; if you distribute a modified version, you must do so under the same license and with its source code. It comes with no
warranty.

The license covers this project's own work: the code, the tools, the icon and the documentation. It does **not** cover Safecracker.
The game, its files, its trademarks and the short script excerpts quoted in the documentation belong to their respective owners, and
this license grants no rights over them.
