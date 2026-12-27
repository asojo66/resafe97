# Development guide

For anyone who wants to fix a bug, complete a feature or study the data. It helps to read
[How the engine works](ARCHITECTURE.md) first.

- [Setup](#setup)
- [Tests](#tests)
- [Game scripts](#game-scripts)
- [Investigating a bug](#investigating-a-bug)
- [Adding a Lingo feature](#adding-a-lingo-feature)
- [Inspection tools](#inspection-tools)
- [What must not be committed](#what-must-not-be-committed)
- [Publishing a version](#publishing-a-version)
- [Pending work](#pending-work)

## Setup

Prepare the data as explained in the [README](../README.md#installing). The code compiles without it, but nothing can be run or
tested.

Contents of `extracted/`:

| Path | Contents | Used by |
|---|---|---|
| `iso/MEDIA/` | copy of the CD | the engine |
| `movies/` | all the Director movies, prefixed with their room: `R01_DARWIN.DXR` | the engine |
| `decomp/` | one folder per movie with its `.ls` scripts | the engine |
| `system_win.pal` | system palette | the engine |
| `rooms.json` | hotspot tables | only the tools and tests |

**Run every command in this document from `engine/`.**

## Tests

```
cargo test --release
```

The tests play real games without a window: intro, menu, saving and loading, shortcuts, time limit, last safe and ending.
If `extracted/` does not exist they are skipped and show up as passed.

> [!WARNING]
> `tests/play.rs` contains the combination of the last safe.

There are broader checks for changes in the interpreter or in the drawing code:

| Command | What it does | Expected result |
|---|---|---|
| `cargo run --release --bin lscheck` | parses every script | 1507 OK, 0 with errors |
| `cargo run --release --bin monkey 15` | opens the 56 puzzles and clicks at random for 15 virtual seconds | no `STUCK` or `PANIC` |
| `cargo run --release --bin crawl` | clicks the hotspots of every room | no `STUCK` or `PANIC` |
| `cargo run --release --bin clips` | decodes every video | 295 movies, 0 with errors |
| `cargo run --release --bin sctool check ../extracted` | decodes panoramas and sounds, and looks for broken links | 34 rooms, 497 nodes and 6 known issues |

`monkey` accepts a filter as its second argument (`monkey 60 DARWIN`). With the environment variable `FWD=1` it also visits the frames
that come after solving the puzzle. `crawl` accepts a room (`crawl R01`).

## Game scripts

`play` runs a text file with one command per line. It is the quickest way to reproduce a bug:

```
cargo run --release --bin play script.txt
```

```
wait 1
esc
until the frame >= 13
wait 1
click 100 200
until the frame >= 20
goto R00 2
shot room.png
at 5 click 300 150
movie R01 DARWIN
sprites
shot puzzle.png
```

This script skips the intro, starts a game, walks to a node, opens a puzzle and saves two screenshots.

Some puzzles open with a text that waits for a click. Because the clock is virtual, `play` would wait forever: schedule the click with
`at` before opening the puzzle, as above, or set `AUTO=1`.

| Command | Effect |
|---|---|
| `wait S` | lets S seconds of game time go by |
| `until EXPR` | waits up to 60 seconds for a Lingo expression to become true |
| `click X Y`, `move X Y`, `drag X1 Y1 X2 Y2` | mouse, in 640x480 coordinates |
| `rclick X Y` | right button |
| `key C`, `ctrl C`, `esc` | keyboard |
| `hold CODE S` | keeps a key down for S seconds: 16 and 17 zoom, 37 to 40 turn |
| `goto Rxx NODE` | walks through the hotspots to that node |
| `movie Rxx PUZZLE` | opens a puzzle directly |
| `hs N` | turns until hotspot N is visible and clicks it |
| `sp N`, `cast NAME` | clicks a sprite by channel or by the name of its member |
| `do LINGO`, `print EXPR` | runs or evaluates Lingo |
| `sprites`, `hot` | lists the sprites or the hotspots |
| `shot F.png` | saves a screenshot |
| `at S click X Y`, `at S shot F.png` | schedules the action in S seconds (decimals allowed), even if a script or a transition is blocking |

Environment variables:

| Variable | Effect |
|---|---|
| `V=1` | prints the trace while running |
| `AUTO=1` | clicks when a script waits for too long; quits if nothing happens for a long time |
| `SC_DATA=path` | uses another data folder |

## Investigating a bug

1. **Look at `resafe97.log`**, or at the warnings `play` prints at the end. Almost everything the engine does not understand ends up
   there: functions and properties not implemented, missing members or files.
2. **Reproduce it with a game script**, so that it does not depend on your hand.
3. **Read the original script** in `extracted/decomp/<movie>/`. The name of each `.ls` gives its type and number: `CastScript` belongs to
   a member, `ScoreScript` to a frame or sprite, `ParentScript` is an object and `MovieScript` holds the common functions. Shared code
   is in `decomp/MEDIA_SHARED_cxt` and `decomp/Main_eng`.
4. **Look at the timeline** with `sctool score`: which member and script each channel has in each frame.
5. **Watch the state** with `sprites` and `print gVariable` right before and after the failure.
6. **Ask what Director would do**, not what seems reasonable. Most bugs were details such as the value of `char 1 to 0` or the size of an
   unstretched sprite. Do not add exceptions for a particular puzzle if the general rule can be fixed.

If the window freezes, a script is in a waiting loop that polls something which does not call `soft_pump()`. See
[Scripts that block](ARCHITECTURE.md#scripts-that-block).

## Adding a Lingo feature

- **Function** (`name(...)`): a branch in `Player::builtin`, in `builtins.rs`. The name arrives in lower case and the arguments already
  evaluated.
- **Property** (`the name of ...`): in `the.rs`, where reading and writing are separate.
- **Function of the panorama Xtra**: in `qtvr.rs`.
- **New syntax**: in `lingo/parse.rs`; check the result with `lscheck`.

`lscheck` ends by listing all the functions and properties the game uses and how many times, which helps to decide what is worth doing.

## Inspection tools

Run `sctool` with `cargo run --release --bin sctool` and these arguments:

| Arguments | Result |
|---|---|
| `pano <MEDIA> R01 6 room.png` | whole panorama of a node |
| `pano <MEDIA> R01 6 room.png hot` | the same, with the hotspots in colour |
| `view <MEDIA> R01 6 90 0 56 view.png` | perspective view: angles and field of view |
| `cast <movie> <folder>` | exports the pictures of a movie |
| `score <movie>` | libraries, labels and timeline |

`<MEDIA>` is `../extracted/iso/MEDIA`, and the movies are in `../extracted/movies`. `clips <folder> sheet.png` also saves a sheet with one
frame of each video.

`tools/` holds three Python scripts to study single files: `dir_survey.py` (chunks and members of the movies), `mov_atoms.py` (atom tree
of a `.MOV`) and `iso9660.py` (lists or extracts a CD image).

## What must not be committed

The `.gitignore` works the opposite way to the usual one: it **ignores everything** and only allows the code, the tests, the icon, the
Python scripts and the documentation. A new kind of file will not show up in `git status` until it is added there.

Never commit, not even with `git add -f`:

- Game files or anything generated from them, including the `.ls` scripts, the tables and screenshots.
- Saved games, logs or personal paths.
- Director, ProjectorRays or other third-party programs.

If the engine needs a piece of data from the game, `tools/prepare.py` must extract it from each user's copy.

## Publishing a version

`.github/workflows/build.yml` builds the packages for the three systems on every push to `main`; they can be downloaded from the run's
page. To publish a version:

1. Change `version` in `engine/Cargo.toml`, build so that `Cargo.lock` follows, and add its section to `CHANGELOG.md`.
2. Push to `main` and wait for the build to pass.
3. Push a tag with the same number: `git tag v1.0.0` and `git push origin v1.0.0`.

The tag publishes the release with its packages and their checksums. The notes are the section of the changelog.

## Pending work

- Complete a whole game and check the solution of every puzzle.
- Try other editions and languages. The scripts provide for English, Italian, German, Swedish, Spanish, French and Dutch.
- Play on Linux and macOS. The programs are built and open their window, but nobody has played with them.
- Check whether saved games can be exchanged with the original program.
