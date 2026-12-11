# File listing

Full SHA-1 list of the disc: [cd-sha1.txt](cd-sha1.txt).

## CD/ (disc contents, 54 files, 102 MB)

### Root — InstallShield 3 setup + help

| File | Size | Purpose |
|---|---:|---|
| `AUTORUN.INF` | 48 | `open=setup.exe`, `icon=data\Mulle.ico` |
| `SETUP.EXE`, `SETUP.INI`, `SETUP.INS`, `SETUP.BMP`, `SETUP.DBG` | — | InstallShield 3 launcher and script. `AppName=Mulle_Meck_bygger_bil`, needs 200,000 KB free |
| `_SETUP.LIB`, `_SETUP32.LIB`, `_SETUP.DLL`, `_INST16.EX_`, `_INST32I.EX_`, `_ISDEL.EXE`, `_ISRES.DLL` | — | InstallShield engine. **Not needed to play** |
| `MULLEBIL.HLP` | 50,629 | WinHelp. The game opens it from the CD root (`gCDPath & "MulleBil.hlp"`). Identical to the install copy |

### DATA/ — files the installer copies to the HD

| File | Size | Purpose |
|---|---:|---|
| `MULLE32.EXE` | 1,512,594 | Win32 D6 projector holding `StartCD.dir`. Identical to `../Mulle32.exe` |
| `MULLE16.EXE` | 1,134,544 | Win 3.1 (16-bit) projector |
| `FILEIO.X32` / `FILEIO16.X16` | 72,192 / 38,528 | FileIO Xtra (32/16-bit). Copied to `<install>\Xtras\` |
| `DATA.CST` | 42,326 | **Pristine save cast** (no users). Differs from the played `../Data/Data.cst` |
| `MULLE.ICO` | 766 | Icon; also the "is the CD inserted?" probe file |
| `MULLEHEM.HTM`, `ONLINE.HTM` | — | Meta-refresh links to dead 1997 websites |

### MOVIES/ — the game (D6, protected, uncompressed)

| File | Size | Kind |
|---|---:|---|
| `LBSTART.DXR` | 1.0 MB | first movie (intro) |
| `00.CXT` | 5.4 MB | shared cast "00": core framework scripts, UI bitmaps, sounds |
| `CDDATA.CXT` | 41 MB | shared cast "CDdata": all car parts, world objects, voice clips, part and world DB text |
| `TEMPPLUG.CXT` | 905 B | empty cast used as a slot for loading plugin casts |
| `UNLOAD.DXR` | 17 KB | 2-script trampoline back to the junk yard |
| `02`–`18.DXR` | 0.2–8.4 MB | main scenes (see [movies.md](movies.md)) |
| `82`–`94.DXR` | 0.4–2 MB | destinations visited while driving |

Byte order is mixed: `02`, `04`, `LBSTART` and `UNLOAD` are big-endian (`RIFX`, saved on a Mac). The rest are little-endian (`XFIR`).

### XTRAS/ — loaded at runtime from the CD with `openXLib`

| File | Purpose |
|---|---|
| `KEYPOLL.X32` / `.X16` | KeyPoll Xtra: raw key state for driving (`05`) |
| `PMATIC.X32` / `.X16` | PrintOMatic Xtra: printing the diploma (`08`). Registered in Lingo with a serial |

## Install folder (repo root): an HD install made earlier

| Path | Note |
|---|---|
| `Mulle32.exe` | = `CD/DATA/MULLE32.EXE` |
| `MulleBil.hlp` | = `CD/MULLEBIL.HLP` |
| `Xtras/Fileio.x32` | = `CD/DATA/FILEIO.X32` |
| `Data/Data.cst` | **played** save (user "hejsan", 1 car) |
| `Bilar/`, `Plugins/` | empty: saved-car text files and plugin casts go here |
| `DeIsL1.isu` | InstallShield uninstall log |
| `MulleHem.htm`, `Online.htm` | dead web links |
