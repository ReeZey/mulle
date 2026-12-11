# Movies and casts

Every movie links the same external casts (the original paths come from the developer's machine, `C:\dok\Mulle\MvNoProt\`):

| castLib name | Linked file | Shipped as | Location at runtime |
|---|---|---|---|
| `00` | `00.cst` | `MOVIES/00.CXT` | CD `Movies\` |
| `data` | `data.cst` | `DATA/DATA.CST` → copied to `<HD>\Data\data.cst` | HD (writable) |
| `CDdata` | `CDdata.cst` | `MOVIES/CDDATA.CXT` | CD `Movies\` |
| `tempPlug` (only in `10`) | `tempPlug.cst` | `MOVIES/TEMPPLUG.CXT` | CD; Lingo re-points its `fileName` at plugin casts |

Exceptions: `LBSTART` links only its internal cast, and `UNLOAD` links only `00`.

The casts are found through `the searchPath` = `[CD\Movies\, HD\Plugins\, HD\data\]`.

## Scene map

The roles are inferred from script names and handlers.

| Movie | Role | Members (bmp/snd/script/other) | Notes |
|---|---|---|---|
| `LBSTART` | Intro / splash | 71/1/6 | Waits for sound 2, then `go(1,"10")`. Clicking skips to the "Leave" marker |
| `10` | **User login / name entry**, plugin import | 121/14/22 | `checkForPlugins()`, `xferPluginCasts`; lists users from `data` |
| `02` | **Junk yard** (6 piles behind doors) | 80/16/20 | `PileBH`, `DoorBH`, `DragPartBH`, `preloadDoor1..6`; a link to the diploma |
| `03` | **Garage / workshop** (build the car) | 76/61/30 | `CarPartBH`, `SaveCarBH`, `FetchCarBH`; Figge and Buffa shops |
| `04` | **Yard outside the garage** | 50/35/61 | Mailbox and packages, car port (`CarPortBH` → driving) |
| `05` | **Driving on the world map** | 157/87/23 | `CarDriving`, `Wheels`, petrol and medals; **KeyPoll**; has a `Cheats` script |
| `06` | **Save / load cars to disk** | 59/14/17 | FileIO: `createFile`/`writeString`/`readFile` in the `Bilar\` folder |
| `08` | **Diploma: view and print** | 19/0/10, 6 rich text | **PrintOMatic** |
| `12` | Quit / outro | 17/3/4 | Plays the goodbye sound, then `killall()` and `quit()` |
| `13` | File-picker dialog (import cars) | 2/1/8 | `getNthFileNameInFolder` + FileIO read |
| `18` | World chooser | 8/1/7 | Scroll list of worlds |
| `82`–`93` | **Destinations** (farm, ferry, petrol station, bridges…) | small | Each is one location scene, reached from `05` |
| `94` | Destination with judging and points (car show?) | 25/10/7 | `PointsBH`, `JudgeBH` |
| `UNLOAD` | Trampoline | 0/0/2 | `go("j"&myLastPile, WhereFrom)` |
| `00.CXT` | Shared framework | 229/54/47 | `MulleGlobals`, `PathGlobals`, `Parts`, `Users`, `Car`, `Worlds`, `Maps`, `Missions`, `Sound`… (4.8k lines) |
| `CDDATA.CXT` | Shared content | 462/221/13, 433 text | Part, world and mission DBs as `STXT`, plus `Object*Script` parent scripts for map objects |

The full chunk dump is in [dirinfo-raw.txt](dirinfo-raw.txt). The Lingo is in `extracted/movies/<FILE>/<name>/casts/*/`.

## Navigation (go() calls)

```
LBSTART ─▶ 10 (login) ─▶ 03 (garage) ◀─▶ 02 (junk yard) ◀─▶ UNLOAD
                           │  ▲               │
                           ▼  │               └─▶ 08 (diploma)
                          04 (yard) ─▶ 05 (drive) ─▶ 82..94 (destinations) ─▶ back via gDir.returnTo
                           │
                           └─▶ 06 (save/load, markers "save"/"load")
any ─▶ 12 (quit)
```

`go()` targets use bare names (`"03"`, `"05"`, `"unload"`), so the player resolves the extension.
