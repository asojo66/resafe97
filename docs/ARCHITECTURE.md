# How the engine works

- [The idea](#the-idea)
- [From files to screen](#from-files-to-screen)
- [Code map](#code-map)
- [Director concepts](#director-concepts)
- [The main loop](#the-main-loop)
- [Scripts that block](#scripts-that-block)
- [The Lingo interpreter](#the-lingo-interpreter)
- [Panoramas and objects](#panoramas-and-objects)
- [Drawing](#drawing)
- [Video and sound](#video-and-sound)
- [The platform layer](#the-platform-layer)
- [Behaviour that must be preserved](#behaviour-that-must-be-preserved)
- [Differences from the original](#differences-from-the-original)

## The idea

Almost all of Safecracker is written in **Lingo**, the language of Macromedia Director: the menu, the interface, the inventory, saving,
and 56 puzzles, in about 18,000 lines. There were two options: rewrite it by hand or run it. This engine runs it.

That is why the Rust code **knows nothing about the plot**. There is no function that solves a safe. What you will find is a player for
Director 5 movies with just enough features for the game's scripts to believe they are still in 1997. When a puzzle misbehaves, the
cause is nearly always a Director feature that the engine imitates badly.

## From files to screen

```mermaid
flowchart LR
    subgraph prep["Once: tools/prepare.py"]
        CD["CD and installed files"] --> MOVIES["extracted/movies<br/>Director movies"]
        CD --> MEDIA["extracted/iso/MEDIA<br/>panoramas, video, sound"]
        MOVIES -->|ProjectorRays| LS["extracted/decomp<br/>Lingo as text (.ls)"]
    end
    subgraph run["When playing: engine"]
        MOVIES --> DIR["director.rs<br/>score, sprites, bitmaps"]
        LS --> PARSE["lingo/parse.rs<br/>syntax tree"]
        DIR --> PLAYER["player<br/>player and interpreter"]
        PARSE --> PLAYER
        MEDIA --> PLAYER
        PLAYER --> PLAT["platform<br/>window, sound, mouse"]
    end
```

The game's movies are protected: they only keep the bytecode, not the text of the scripts. ProjectorRays rebuilds the text and the
engine reads the result. The engine does **not** interpret the bytecode.

## Code map

Everything is in `engine/src`.

### Formats

These modules read files and know nothing about the game. Each format is described in [FORMATS.md](FORMATS.md).

| File | Purpose |
|---|---|
| `director.rs` | Director 5 container: libraries, members, bitmaps, texts, palettes, score and labels |
| `mov.rs` | QuickTime container: tracks, sample tables and edits |
| `video.rs` | `.MOV` playback (`Clip` is the file, `Reel` the decoding state) and the RPZA, RLE and JPEG codecs |
| `cinepak.rs`, `smc.rs` | Cinepak and Apple Graphics codecs |
| `pano.rs` | QTVR 1.0 panoramas: nodes, links, hotspots and cylindrical projection |
| `audio.rs`, `ima4.rs` | WAV, AIFF, `snd ` resources and Apple ADPCM |
| `rooms.rs` | room tables for the tools; the game does not use them |

### Lingo

| File | Purpose |
|---|---|
| `lingo/parse.rs` | lexer and parser; produces `Script`, `Handler`, `Stmt` and `Expr` |
| `lingo/value.rs` | the `Value` type and the rules to convert, compare and print values |

### Player

| File | Purpose |
|---|---|
| `player/mod.rs` | the `Player` struct: movies, frames, channels, events, video and sound |
| `player/interp.rs` | runs the syntax tree: variables, loops, text chunks and calls |
| `player/the.rs` | properties: `the mouseH`, `the locV of sprite 5`... |
| `player/builtins.rs` | built-in functions of Director and of the file and sound Xtras |
| `player/qtvr.rs` | replaces the QuickTime VR Xtra |
| `player/render.rs` | picture composition, texts and sprite trails |
| `player/transition.rs` | the stage transitions: wipes, slides and dissolves |
| `player/tweaks.rs` | deliberate changes to the original game |
| `player/assets.rs` | finds files from their 1997 paths and caches whatever has been decoded |
| `player/platform.rs` | the interface with the outside, and a windowless version for tests |
| `player/driver.rs` | drives games with text commands, for tests |

### Programs

| File | Purpose |
|---|---|
| `main.rs` | the game: window, sound, keyboard, mouse and Windows dialogs |
| `bin/play.rs`, `monkey.rs`, `crawl.rs` | automated tests |
| `bin/lscheck.rs`, `clips.rs`, `sctool.rs` | data checks and inspection |

## Director concepts

A few ideas are enough to read the code. The engine uses Director's own names:

| Term | Meaning | In the code |
|---|---|---|
| **Movie** | a `.DXR` file with its timeline and scripts | `Movie` |
| **Cast member** | a resource: picture, text, sound, video or script | `director::Member`, `MemberId = (library, number)` |
| **Cast library** | a collection of members, either internal or in a shared `.CXT` | `CastLib`, `LibRef` |
| **Score** | the timeline: what each channel holds in each frame | `director::Score` |
| **Sprite** or **channel** | one of the 48 layers of the screen, showing a member | `Channel` |
| **Puppet** | a channel controlled by a script; the score stops changing it | `Channel::puppet` |
| **Ink** | how a sprite is mixed with whatever is below | `Channel::ink` |
| **Handler** | a Lingo function, such as `on mouseUp` | `parse::Handler` |
| **Xtra** | a binary extension for Director | `builtins.rs`, `qtvr.rs` |

## The main loop

`main.rs` calls `Player::step()` until the game ends. Each call is one turn of the playback head:

```mermaid
flowchart TD
    A["step()"] --> B{"is another<br/>movie pending?"}
    B -->|yes| C["load_movie(): stopMovie,<br/>load, startMovie"] --> Z["end of the turn"]
    B -->|no| D["pump(): window, mouse,<br/>video and sound"]
    D --> E["dispatch(): mouse and<br/>keyboard events"]
    E --> F["idle handler"]
    F --> G{"is the frame<br/>time over?"}
    G -->|no| D
    G -->|yes| H["the frame's exitFrame"]
    H --> I{"did the script<br/>go somewhere?"}
    I -->|yes| Z
    I -->|no| J["enter_frame(next)"] --> Z
```

**Entering a frame** (`enter_frame`) copies the score to the channels that are not puppets, starts sounds and transitions, draws, and
runs `enterFrame`.

**A click is handled in Director's order** (`dispatch`), stopping at the first taker:

1. `the mouseDownScript`, if there is one. If it calls `dontPassEvent`, the event ends there.
2. The sprite's script.
3. The script of the member shown by the sprite.
4. The frame's script.
5. The movie scripts.

The sprite that receives the click, which is also `the clickOn`, is the topmost one under the mouse that has a script of its own or in
its member, even an empty one. The minesweeper depends on it: its board is a sprite whose script has no handlers.

**`go` behaves in two ways.** To another frame of the same movie it acts at once: the rest of the handler already sees the new
sprites. To another movie it is stored in `pending`, and the movie is loaded once the running scripts finish. `play` works the same way
but also pushes the place to return to; this is how puzzles are entered and left.

## Scripts that block

The 1997 scripts wait by keeping the processor busy:

```lingo
repeat while soundBusy(1)
  nothing()
end repeat
```

In a modern program this would freeze the window. The interpreter walks the tree recursively, so it cannot suspend a script halfway.
The solution is the other way round: **the functions used inside those loops service the window**.

- `soft_pump()` yields to the system for an instant and calls `pump()` at most 60 times per second. It is used by `nothing`,
  `soundBusy`, `the ticks`, `the movieRate` and other queries.
- `update_stage()`, which implements `updateStage`, draws, services the window and enforces a minimum pause of 8 ms. Many animations
  relied on computers being slow. The minesweeper at the reception (`SWEEPER`) is the exception and runs without a pause.

Events that arrive during a block are queued. If a script has blocked for more than half a second, `drop_stale()` discards the complete
clicks made meanwhile, so that they do not all fire at once at the end.

Any new function that a script may poll in a loop has to call `soft_pump()`. Otherwise the game hangs.

## The Lingo interpreter

`CastFile::open` reads the `.ls` files of a movie and turns them into trees. The file name gives the library, the type and the member
number: `Cast Internal MovieScript 9 - Handle Handle.ls`.

### Which function gets called

`call_expr` resolves `name(a, b)` in this order:

1. If the first argument is an object, the handler in its parent script.
2. If it is `script "X"`, an instance is created and its handler called. This is how `new(script "Timer Parent")` works.
3. A handler in the same script.
4. A handler in the movie scripts, in library order.
5. A built-in function (`builtin`).

Anything unknown does not stop the game: it is logged and evaluates to `VOID`.

### Variables

`load` looks first among the locals, then among those declared `global`, and finally among the object's properties. Globals live in
`Player::globals` and survive a change of movie: that is how the game and the puzzles share their state.

There is one necessary oddity: an undeclared variable passed as the **first argument** is also looked up among the globals. The
original bytecode did this and several scripts depend on it.

### Text chunks

`char`, `word`, `item` and `line` are implemented in `range` (locate), `splice` (replace) and `delete`. A final 0 means "just the first
one": `char 1 to 0` equals `char 1`. Without that rule, saving a game ends in an infinite loop.

### Code inside texts

`do "..."` and `value("...")` compile text on the fly. The game uses them a lot: it runs `do(gFrameScript)` on every frame of the
exploration. That is why the results are cached (`parsed` and `exprs`).

## Panoramas and objects

The game talks to the QuickTime VR Xtra through functions named `QTVR...`. `qtvr.rs` implements them for two kinds of movie:

- **`Kind::Pano`**: a room. It holds the movie, the current node and the view (`pan`, `tilt`, `fov`).
- **`Kind::Obj`**: an object turned with the mouse. It is a video whose frames form a grid of angles.

The key function is `QTVRMouseOver`. The game calls it on every frame while the mouse is over the panorama and expects a text:

| Answer | Meaning |
|---|---|
| `0` | nothing happened |
| `pan ,0` | the view has turned: the compass must be updated |
| `jump,150` | a link to another node has been followed |
| `anim,177` | click on hotspot 177, of type `anim`; the other types work the same way |

Links between nodes are resolved by the engine, as the Xtra did. All other types are resolved by the game's Lingo.

**Projection.** `pano::render` goes through the pixels of the window, works out which point of the cylinder each one looks at and takes
the colour with bilinear interpolation, splitting the rows between several threads. `pano::pick` does the same calculation on the
hotspot picture. Both share `Projector`, so what you see and what you click always match.

## Drawing

The stage is 640x480 but it is composed at twice that size (`SCALE = 2`): panoramas and texts look sharper, and the original pictures
are enlarged without smoothing. The window can be resized.

`render()` builds a list of the elements on screen (`Item`) and compares it with the previous one. Only the rectangle that has changed
is repainted. Code that modifies a resource already on screen must change its version (`ver`), or the change will not show.

Inks implemented:

| Ink | Effect |
|---|---|
| 0 | opaque |
| 1, 36 | white is transparent |
| 2 | inverts whatever is below; used for the inventory selection |
| 3 | paints white where the picture is black |
| 8 | silhouette: only white connected to the border is transparent, and clicks outside the silhouette do not count |

Videos marked as "direct to stage" cover the other sprites, as in QuickTime. Channels 46 to 48 always stay on top, because the game
uses them to show documents.

## Video and sound

The clock of each video is computed from the time of day, not by counting frames: `tick_videos` works out which frame is due and
decodes from the last key frame if necessary. `the movieTime` is measured in ticks of 1/60 of a second.

Sound voices are identified by a number:

| Voice | Use |
|---|---|
| 1 to 8 | Director sound channels (`puppetSound`, `sound playFile`) |
| 100 and up | sounds of the DirectSound Xtra: ambience, doors and effects |
| 1000 + channel | soundtrack of the video in that channel |

The engine works out when each sound ends from its length, without asking the sound card. Waits therefore behave the same on a computer
without sound and in the tests.

## The platform layer

The player only knows the outside through the `Platform` trait: time, window and events (`pump`), waits, sound and dialogs. There are
two implementations:

- **`Desktop`** (`main.rs`): window with minifb, sound with rodio and dialogs with rfd.
- **`Virtual`** (`platform.rs`): no window, no sound and **its own clock**. Each query advances a few milliseconds, so ten minutes of
  play are simulated in seconds. All the tests are built on it.

To bring the game to another system you need another implementation of `Platform` and a source of fonts. `render::fonts` looks for Arial
or a similar one in the folders where Windows, Linux and macOS keep them.

## Behaviour that must be preserved

Each of these caused a bug in some puzzle:

- Sprites without the stretch flag use the member's size, not the one stored in the score.
- A sprite with **trails** leaves its picture behind when it moves. The minesweeper draws its hundred tiles with a single sprite.
- Adding a number to a text that is not a number leaves the text as it is. It is not confirmed that Director did this, but the
  minesweeper adds 1 to the neighbours of each mine, which may be mines (`"*"`) themselves.
- Some panorama links have a field of view of 0, such as the one out of the phone box.
- `the memberNum of sprite` accepts numbers of members that do not exist: some scripts overshoot and fix it on the next line.
- `go(the frame)` inside `enterFrame` must not enter the frame again.
- 16 and 32-bit pictures are only stored in planes when compressed.
- A sound member that points to an external file never loops.
- Some pictures and sounds share a name: `puppetSound` must choose the sound.
- `DUMMY.CXT`, `MAIN_ENG.CXT` and `MAIN.CST` are the same cast: `Main_eng.cxt`.
- Each movie is loaded afresh, but shared casts keep the changes made to their texts.

## Differences from the original

- The picture is computed at twice the resolution.
- The inventory scrolls by time. In the original it depended on the speed of the PC and was impossible to control on fast computers.
- Printing the certificate saves a BMP file.
- The discarding of clicks during long waits and the smoothness when looking around were tuned by hand.
- Panoramas are always drawn with full correction. The partial/full option is gone from the menu and from the game's frame:
  `tweaks.rs` keeps its buttons off the stage and patches the backgrounds where they were painted when it loads them. The Xtra's
  `QTVRSetWarpMode` and `QTVRSetQuality` are accepted but change nothing.
- The zoom belongs to the player (`Player::zoom`): it stays when walking, changing rooms and leaving a puzzle. The original went back to
  56 degrees, or to whatever the link or the script said. `QTVRSetFOV` is therefore ignored.
- Dissolves are crossfades instead of loose pixels, and no transition lasts more than one second.
