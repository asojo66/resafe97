# Inside the original game

How Safecracker was programmed, according to the scripts and data of the English edition for Windows. Everything is explained in our
own words; no code from the game is included.

> [!WARNING]
> This document describes the structure of the game: rooms, puzzles and objects. It contains no combinations or solutions.

- [Overview](#overview)
- [Parts](#parts)
- [Start-up](#start-up)
- [The main movie](#the-main-movie)
- [The screen](#the-screen)
- [Exploration](#exploration)
- [Puzzles](#puzzles)
- [Inventory](#inventory)
- [Time and percentage](#time-and-percentage)
- [Saved games](#saved-games)
- [Sound](#sound)
- [The rooms](#the-rooms)
- [Global variables](#global-variables)
- [Bugs and oddities](#bugs-and-oddities)

## Overview

The player starts in a phone box at 19:30, with **ten minutes** to get into Crabb's mansion and **twelve hours** to open all its safes.
Movement is from point to point, as in Google Street View: each point is a 360-degree panoramic picture with areas that can be clicked.

| Item | Amount |
|---|---|
| Rooms with a panorama | 34 |
| Viewpoints (nodes) | 497 |
| Active hotspots | 2414 |
| Director movies with puzzles | 56 |
| Scripts | 1507, about 18,000 lines |
| `.MOV` files | 295 |

## Parts

| Part | Where | What it is |
|---|---|---|
| Launcher | `sc_eng.exe` | Director 5 projector with a small movie inside |
| Main movie | `SC_DATA/Main_eng.dxr` | menu, exploration, transitions and ending |
| Interface resources | `SC_DATA/Main_eng.cxt` | frame, buttons, icons, documents and scripts of the controls |
| Shared code | `MEDIA/SHARED.CXT` | panoramas, inventory, sound and utilities |
| Rooms | `MEDIA/Rxx/Rxx.MOV` | QuickTime VR 1.0 panoramas |
| Puzzles | `MEDIA/Rxx/*.DXR` | one Director movie per puzzle |
| Objects | `MEDIA/OBJECTS/*.MOV` | objects that can be turned |
| Sounds | `MEDIA/SOUNDS`, `DOORS`, `AMBIENT` | effects, doors and music |

Director could not do everything the game needed, so it relies on extensions (Xtras): **QTVRW32** for the panoramas, **DSOUND_R** for
sound, **FILEIO** for saved games and **KEYPOLL** to read the keyboard during videos.

The code keeps traces of other versions: branches for the Mac (`gMachine`, paths with `:`) and texts in seven languages selected with
`gLanguage`.

## Start-up

1. `sc_eng.exe` initialises the global variables.
2. It looks for the CD by trying drives `B:` to `Z:` until it finds `MEDIA\intro.mov`.
3. It checks for at least 16-bit colour, QuickTime and DirectSound.
4. It opens the main movie, `MAIN_ENG`.

ReSafe97 pretends that the CD is in drive `D:` and answers yes to every check.

## The main movie

The timeline of `Main_eng` works as a state map. A frame script with `go(the frame)` keeps the game in one state, and
`go(label("..."))` moves it to another.

| Label | Frame | State |
|---|---|---|
| `START` | 1 | logo |
| `INTRO` | 11 | intro video |
| `MENU` | 12 | main menu |
| `IN` | 17 | setup: creates the objects and opens the first room |
| `MAIN` | 20 | **exploration**, where most of the game takes place |
| `PLAYMOVIE` | 25 | jumps to a puzzle movie and restores the room afterwards |
| `NAVG` | 33 | reading books |
| `PAGE SCROLL` | 38 | reading documents page by page |
| `MINI_MENU` | 47 | save, load, pause and quit |
| `QUIT` | 54 | end credits |
| `PADLOCK` | 68 | padlock at the entrance: the only puzzle inside the main movie |
| `GRINDER`, `SECRDOOR`, `FIREPLAC`, `R10_R52`, `21CELLAR`, `37CELLAR`, `48CELLAR`, `CELLAR21`, `CELLAR48`, `EXIT00`, `EXIT55` | 77 to 156 | videos shown when moving between areas |
| `GAMEOVER`, `10_MINUTES`, `12_HOURS` | 165 to 185 | game over because of the time limit |

## The screen

The frame always uses the same channels, also inside the puzzles, so the scripts of its buttons work everywhere:

| Channel | Contents |
|---|---|
| 1 | panorama area: rectangle from (90, 35) to (550, 315) |
| 2 to 24 | free for each puzzle or state |
| 25 to 28 | frame: top, left, right and bottom |
| 29 | MENU, EXIT or BACK button |
| 30 | music switch |
| 31 | slot of the selected object |
| 32 | sign at the top, with the name of the room |
| 33, 34 | percentage and room number |
| 35 | compass: 40 pictures, one every 9 degrees |
| 36, 37 | selection strip and inventory list |
| 38, 39, 40 | down, up and USE |
| 41, 42, 43 | hours, minutes and time bar |
| 44 | partial or full image correction (removed in ReSafe97) |
| 45 | volume |
| 46, 47, 48 | enlarged documents and their arrows |

Controls with a state are **parent scripts** (objects): `Timer Parent`, `PercentDone Parent`, `RoomNum Parent`, `Compass Parent`,
`SoundCntlParent`, `Warp Mode Parent`, `Obj Inventory Parent` and `Scroll Page Parent`.

## Exploration

### Room tables

Each room has an `initSceneRxx` script. It runs on entry and defines:

- `gAmbient`: the music.
- `gSign` or `gSignExeptions` (sic): the sign, either a single one or one per node.
- `gHotSpotInfo`: what each hotspot does, indexed by its number (from 150).

Each hotspot is described with these properties:

| Property | Use |
|---|---|
| `#script` | special handler, if the action is not the usual one for its type |
| `#fileName` | target room, puzzle, object or document |
| `#node` | target node |
| `#hPan`, `#vPan`, `#zoom` | where to look |
| `#sound` | sound effect |
| `#btn` | button to show |

### What happens on a click

The **type** of each hotspot is in the panorama file and the **action** is in the Lingo table. On every frame `PanoFrameScript` asks
the Xtra about the mouse and dispatches according to the type:

| Type | Handler | Effect |
|---|---|---|
| `link` | `handlePanoJump` | go to another node of the room; the Xtra itself makes the jump |
| `cnod` | `handlePanoCnod` | change node without turning the view: open and close doors or drawers |
| `cmov` | `handlePanoCmov` | go to another room |
| `anim` | `handlePanoAnim` | open a puzzle |
| `navg` | `handlePanoNavg` | show an object that can be turned |
| `stil` | `handlePanoStil` | read a document |
| `soun` | `handlePanoSoun` | just a sound |
| `undf` | none | nothing |

The trick behind the doors is that there are two nodes at the same point, one with the door closed and one with the door open. A click
changes the node without moving the view.

`gLastPanoMovieData` stores node, zoom and angles as four words of a text. It is used to return to the same place after a puzzle, and
some puzzles modify it so that the player comes back somewhere else.

## Puzzles

Each puzzle is a separate movie in the folder of its room. This is how it is entered and left:

```mermaid
sequenceDiagram
    participant M as Main movie
    participant P as Puzzle
    M->>M: click on an anim hotspot
    M->>M: already solved? show the "cracked" sign and stop
    M->>M: save the view and go to PLAYMOVIE
    M->>P: play(1, movie)
    P->>P: the player plays
    P->>P: when solved, record the safe and add the percentage
    P->>M: goBackToMain, which calls play()
    M->>M: restoreMainMovie: frame, room and view
```

Almost all of them follow the same pattern in their timeline:

1. An initial frame turns channels into puppets and resets the combination.
2. A looping frame waits for clicks.
3. Each click changes the member of a sprite or the position of a video that acts as a dial or a lever.
4. Pulling the handle compares the combination with the right one. If it is wrong, the lock rattles; if it is right, the movie moves on.
5. The name is added to `gCrackedList`, the percentage goes up and a video shows the door opening.
6. The objects inside are picked up with a click and go to the inventory.

The text member `fOpenOnce` lists the puzzles that cannot be opened again once solved.

Puzzles that need an object check `gClickedOnUse` and `gObjSelectedCode` in their frame script: the USE button only records which
object was used, and each puzzle decides whether it is the right one.

### List of puzzles

The last column is what each one adds to the percentage. Those that add nothing are games, panels, mechanisms or intermediate steps.

| Room | Movie | % |
|---|---|---|
| R00 | PANEL | |
| R01 | BLUESAFE | 2 |
| R01 | DARWIN | 4 |
| R01 | SWEEPER | |
| R02 | FOURDIAL, PASCAL, SWITCHER | 2 each |
| R03 | JUKESAFE | 2 |
| R05 | INDYWIRE | |
| R05 | LIBERTY | 2 |
| R06 | DIASAFE, FILE2 | 2 each |
| R07 | BLOCKKEY, FLOWERS, KEYSAFE | 2 each |
| R07 | BRAILLE | 3 |
| R09 | FILE, KEYBOX | 2 each |
| R10 | KEYDISP | 2 |
| R10 | ULTIM | 4 |
| R10 | ULTIGATE | |
| R11 | VOICE | 4 |
| R11 | LETRTRAY | |
| R12 | FOURDL2 | 2 |
| R12 | GAMEMAC | |
| R13 | KEYSAFE2 | 2 |
| R14 | LOCKER | |
| R18 | CANNON, HARNESK | 2 each |
| R18 | PANELFL1, PANELFL2 | |
| R21 | FRIDGE | 4 |
| R24 | HANDDRY | 2 |
| R27 | BGSWITCH | 4 |
| R27 | STRONGBX | 2 |
| R31 | BOTTI | 2 |
| R32 | CUPBOARD, HEAD | 2 each |
| R34 | CLOCK | 2 |
| R36 | RADIO | 4 |
| R44 | AMIRAL | 2 |
| R46 | PIANO | 4 |
| R46 | TAPEREC | |
| R49 | PYRAMID | 4 |
| R52 | FINAL | 4 |
| R52 | CHESS, HANDPANL, VIDEO | |
| R55 | BARREL, JOKER | 2 each |
| R55 | BANDIT, CLOCKMTR, TEDSHEAD | |
| R58 | 8KEYSAFE | 2 |
| R59 | BLUEPRNT | 2 |
| R59 | COFFIN | |

The table adds up to 97, not 100. `JOKER` adds its points in two different scripts; we have not checked whether both can run.

## Inventory

`gInventoryList` is a sorted list that maps the visible name to an object:

| Property | Use |
|---|---|
| `#objName` | line of the translations field that holds its name; it is also the code the puzzles check |
| `#fileName` | movie of the object, or picture of the document |
| `#use` | what happens when it is selected or used |
| `#pickList` | which pieces of a multi-part document you have, or how many coins |

The most important values of `#use`:

| Value | Meaning |
|---|---|
| `key`, `crank`, `diadisc`, `dispkey`... | used in a puzzle |
| `stil` | a document that can be enlarged |
| `final`, `ulti`, `disp` | sets of papers completed piece by piece |
| `coin` | coins; they add up |
| `banana`, `apple` | can be eaten: the object is replaced by its leftovers |
| `nothing` | does nothing by itself |

The game starts with a banana. When an object is added, the list scrolls to show it first: the others are still there, further up.

## Time and percentage

- `gGameTime` stores the time as text, `"19,30"`. The clock runs in real time and is updated in the `idle` handler.
- At `19,40`, if the room is still R00, the game is over.
- At `07,30` the game is over in any case.
- The value `99,99` means the game has been completed: on returning to the main movie it jumps to the credits.
- If time runs out inside a puzzle, the puzzle empties `gTimeObject` and returns; the main movie notices and shows the ending.
- `gPercentDone` stores two digits separated by a comma, `"0,2"`, because each one selects a picture of the counter.

## Saved games

They are text files whose lines end in CR (`0x0D`). A made-up example:

```
Safecracker saved game file
R01
17
38.4867
-12.6675
inventory 1
[#objName: 6, #fileName: "BANANA.MOV", #use: "banana"]
time
19,31
%done
0,0
crackList
[:]
```

| Lines | Contents |
|---|---|
| 1 | header; on loading, the game checks that it starts with `Safecracker` |
| 2 to 5 | room, node, horizontal angle and vertical angle |
| `inventory N` | N lines, one per object, as Lingo lists |
| `time` | time in the game |
| `%done` | percentage |
| `crackList` | list of opened safes |

On loading, the game evaluates the lists with `value()`. ReSafe97 runs the same scripts, so the format is the same. Exchanging saved
games with the original program has not been tested.

## Sound

In the main movie everything goes through DirectSound, with four fixed channels:

| Global | Use |
|---|---|
| `gChannel1` | the room's music, looped |
| `gChannel2` | effects and doors |
| `gChannel3` | buttons |
| `gChannel4` | telephone and game-over messages |

The puzzles use Director's sound channels (`puppetSound`). DirectSound volume is expressed in hundredths of a decibel, from 0 to -10000.

## The rooms

The names are those shown on the sign at the top. The connections column lists the `cmov` hotspots; there are also stairs, a lift and
secret passages that work through videos or scripts.

| Room | Signs | Leads to |
|---|---|---|
| R00 | phonebox, street, crabb estate, entrance | R01 |
| R01 | reception, ladies, gents | R00, R02, R13, R18 |
| R02 | small showroom | R01, R03 |
| R03 | designers room | R02, R04, R27 |
| R04 | coffee room | R03, R05, R27 |
| R05 | constructors office | R04, R06, R27 |
| R06 | chief engineer | R05, R07, R27 |
| R07 | big showroom | R06, R09, R21 |
| R08 | cloak room | R09, R14 |
| R09 | security guard | R07, R08, R11 |
| R10 | secret room floor 1 | |
| R11 | customer support | R09, R12, R14 |
| R12 | sales & export | R11, R13 |
| R13 | administration | R01, R12, R14 |
| R14 | sick room | R08, R11, R13, R18 |
| R18 | stairwell, corridor, cannon annex, elevator | R01, R14, R27, R32, R34, R48 |
| R21 | kitchen | R07 |
| R24 | wc | R27 |
| R27 | technical design, store room | R03, R04, R05, R06, R18, R24 |
| R31 | dept. chief export | R32, R37 |
| R32 | dept. chief marketing | R18, R31, R37 |
| R34 | purchasing dept. | R18, R36, R44 |
| R36 | company psychologist | R34, R44 |
| R37 | library | R31, R32, R52 |
| R44 | conference room | R34, R36, R46, R48 |
| R46 | music chamber | R44, R48 |
| R48 | secretary's office, kitchen, hall, secret stairwell | R18, R44, R46, R49 |
| R49 | egyptian room | R48, R52 |
| R52 | crabbs office | R37, R49 |
| R55 | cellar | R56, R58, R59 |
| R56 | cellar | R00, R55 |
| R57 | cellar | |
| R58 | cellar | R55 |
| R59 | cellar | R55 |

## Global variables

The ones you will meet most often when debugging:

| Variable | Contents |
|---|---|
| `gSceneName` | current room, `"R01"` |
| `gGoToRoomList` | destination: room, node, horizontal and vertical angle |
| `gHotSpotInfo`, `gCurHotSpot` | the room's table and the clicked hotspot |
| `gLastPanoMovieData` | saved view: node, zoom and angles |
| `gFrameScript` | Lingo that runs on every frame of the exploration |
| `gCurMode` | open document: `"stil"`, `"bndl"` or empty |
| `gInventoryList`, `gObjSelected`, `gObjSelectedCode`, `gClickedOnUse` | inventory and USE button |
| `gCrackedList`, `gPercentDone`, `gGameTime` | progress |
| `gMovieToPlay` | puzzle movie about to be opened |
| `gPathName` | root of the CD, `D:\MEDIA\` |
| `gAmbientOn`, `gCurAmbient` | music |

## Bugs and oddities

- `DIAL#.AIF` and `DIAL*.AIF`, two telephone keys, are referenced but are not on the CD. Neither is the sound `nullSound`.
- One hotspot in R56 (node 78) and another in R18 (node 35) lead to nodes that do not exist (R56/71 and R32/18).
- Five active hotspots exist in the tables but take up no pixels, so they cannot be clicked.
- Most of the `.AIF` files are really WAV files with another extension.
- The internal name of `Main_eng.cxt` is a path on the developers' computer.
- There are leftovers from development: an update system (`UPDATE.TXT`), debugging messages and branches for the Mac.
- Several animations and the inventory scrolling do not measure time and depended on the speed of the computer.
