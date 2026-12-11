# Mulle32.exe — Director 6 projector

- Director **6.0.6** Windows projector runtime (`6.0.6.0r153`, `D60Xtra.MCH` strings, Afterburner/Shockwave support compiled in).
- The movie data is appended near the end of the EXE, at file offset `0x16CA2B`.

## Embedded RIFX layout

| Offset | Chunk | Notes |
|---|---|---|
| `0x16CA2B` | `XFIR` / `APPL` | Projector container. Its `List`/`Dict`/`File` chunks list exactly one file |
| `0x16CB58` | path string | `C:\dok\Mulle\StartCD.dir`, the developer's original path |
| `0x16CB75` | `XFIR` / `MV93`, 18,706 bytes | **StartCD.dir**, an unprotected D6 movie with absolute (EXE-relative) offsets |
| tail | `Fmap`/`FXmp` | Default D5 font-map text. The string `\Material\Installation\CD_rot\DATA\` also leaks here, the developer's build path for the CD root |

No Xtras are bundled inside the projector. `Fileio.x32` sits next to it in `Xtras\`. Lingo also calls `openXLib("misc_x Xobj")`, but only on the Mac path.

## StartCD.dir contents

| Cast # | Member | Type |
|---|---|---|
| 2 | behavior | `on exitFrame` → `start()` |
| 3 | movie script | `start`, `getCDPath` |
| 4 | movie script | `installMac` (Mac-only install path) |

The score (`VWSC`, 6 KB) is tiny: frame 1 runs the behavior. Decompiled source is in `extracted/StartCD/`. The logic is explained in [startup-flow.md](startup-flow.md).

## How it was extracted

`projectorrays version Mulle32.exe` fails ("Codec unsupported \x04\x00\x00\x00"), so the movie was carved out by hand:

```bash
python3 -I tools/extract_embedded.py Mulle32.exe 0x16cb75 extracted/StartCD/StartCD.dir
projectorrays decompile extracted/StartCD/StartCD.dir -o <outdir> --dump-scripts
```

The tool copies the `XFIR` block and subtracts the base offset from the imap's mmap pointer and from every mmap entry.

## Relevance for DirPlayer

DirPlayer doesn't need the EXE. We can either:
1. load `StartCD.dir` and fake the CD layout so `getCDPath()` succeeds, or (simpler)
2. skip the boot movie and start at `CD/MOVIES/LBSTART.DXR`, after setting the globals `gCDPath`, `gHDPath`, `gHelpFile` and `gTempCast` and the `searchPath` ourselves (see [startup-flow.md](startup-flow.md)).
