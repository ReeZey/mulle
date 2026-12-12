# Inventory — "Bygg bilar med Mulle Meck" (Levande Böcker, 1997)

Swedish children's car-building game made in **Macromedia Director 6.0** for Windows 3.1/95 and Mac.

Sweeps: 2026-12-11. The first pass looked at the install folder only. The second pass covered `CD/`, the real disc contents.

## Layout of this workspace

| Path | What it is |
|---|---|
| `CD/` | **The disc contents** (102 MB, 54 files, uppercase ISO-9660 names). Treat as read-only |
| `Mulle32.exe`, `MulleBil.hlp`, `Data/`, `Xtras/`, `Bilar/`, `Plugins/`, `DeIsL1.isu` | An existing **HD install** made by the CD's InstallShield setup. `Data/Data.cst` is a played save |
| `extracted/StartCD/` | Boot movie carved out of `Mulle32.exe`, plus its decompiled Lingo |
| `extracted/movies/<FILE>/` | ProjectorRays output for every CD movie and cast: an unprotected `.dir`/`.cst` plus `casts/*/*.ls` source (329 scripts) |
| `tools/` | Python helpers (`riflist.py`, `extract_embedded.py`, `dirinfo.py`, `score_sounds.py`), `serve.py` (local server) and `build-dirplayer.sh` |
| `game/`, `player/`, `play.html` | The playable setup (see [dirplayer-plan.md](dirplayer-plan.md)) |
| `third_party/`, `patches/` | DirPlayer source with fixes, the originals, and the fixes as a patch |

## Headline findings

1. **The game is complete.** It has 25 movies (`.DXR`), 2 shared casts (`00.CXT`, `CDDATA.CXT`), an empty plugin cast and a save template. All are D6, protected but **not** Afterburner-compressed. ProjectorRays decompiles all of them cleanly.
2. **No QuickTime or AVI, no MCI.** Media is bitmaps, `snd` sounds, text, rich text, film loops and transitions. That is a good fit for DirPlayer.
3. **Xtras**: FileIO (car save and load, plugin import), KeyPoll (keyboard driving in `05`), PrintOMatic (printing the diploma in `08`). KeyPoll and PrintOMatic are only `openXLib`'d at runtime, and the code checks whether they are present.
4. **The boot path is replaceable.** `StartCD.dir` (inside the EXE) only sets `gCDPath`/`gHDPath`/`gHelpFile`. Then `PathGlobals` in `00.CXT` has a built-in fallback: **if `gCDPath` is VOID it uses `the moviePath` as the CD root.** So opening `MOVIES/LBSTART.DXR` directly should work, apart from the plugin and car paths, which then point at `C:\Levande\…`.
5. **Watch out for names.** Movies link their external casts as `00.cst`, `data.cst`, `CDdata.cst` and `tempPlug.cst`, but the disc has `00.CXT`, `CDDATA.CXT`, `TEMPPLUG.CXT` (uppercase, `.cxt`). Lingo also says `go(1,"03")`, `"LBstart"` and `"unload"`. DirPlayer needs case-insensitive lookup with `.cst`↔`.cxt` and `.dir`↔`.dxr` fallback, or we rename and copy.
6. **Persistence**: game state lives in the `data` cast (`data.cst`) and is written back with `save(castLib "data")`. Saved cars are separate text files written with FileIO into `Bilar\`.

## Documents

| File | Contents |
|---|---|
| [files.md](files.md) | Every file, on the CD and in the install folder: type, size, purpose |
| [movies.md](movies.md) | Per-movie scene map, member counts, cast links and navigation graph |
| [startup-flow.md](startup-flow.md) | Boot chain: `Mulle32.exe` → `StartCD.dir` → `LBSTART` → `10` …, plus the path globals |
| [lingo-deps.md](lingo-deps.md) | Xtras, FileIO, cast saving and other runtime features DirPlayer must support |
| [save-data.md](save-data.md) | The `data.cst` save format (pristine CD template vs the played copy) |
| [projector.md](projector.md) | `Mulle32.exe` internals and how `StartCD.dir` was carved out |
| [dirplayer-plan.md](dirplayer-plan.md) | **How to play it in DirPlayer**: setup, files, next steps |
| [dirplayer-compat.md](dirplayer-compat.md) | DirPlayer bugs found and fixed, known gaps, debug recipes |
| [3ds-preview.md](3ds-preview.md) | How the game looks at 3DS resolution, and the live preview page |
| [3ds-port.md](3ds-port.md) | The native build (`native/`), measurements against Old 3DS limits, and the port plan |
| `cd-sha1.txt`, `dirinfo-raw.txt` | Hashes of every CD file, and the raw chunk and member dump from `tools/dirinfo.py` |

## Tools on this machine

- `projectorrays` 0.2.1. Handles every movie and cast here; fails only on the projector EXE itself.
- DirPlayer standalone 0.8.1 AppImage in `~/Downloads`. FUSE mounting failed in this sandbox, so use `--appimage-extract`.
- `wine`, `7z`, `innoextract`.
