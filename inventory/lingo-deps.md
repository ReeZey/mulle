# Runtime dependencies (what DirPlayer must handle)

Scanned across all 329 decompiled scripts. The counts are files that match.

## Xtras

| Xtra | Where | Use | Can it be missing? |
|---|---|---|---|
| **FileIO** | `StartCD`, `00` (2), `06` (2), `13` (1) | CD probe; save and load cars as text files (`createFile`, `openFile`, `writeString`, `readFile`) in `Bilar\` | Boot (`StartCD`) needs it. In-game save/load needs it. The core loop does not |
| `getNthFileNameInFolder` | `00`, `06`, `13` | Lists the Xtras folder, the plugins folder and the saved cars | Needs a VFS directory listing |
| **KeyPoll** | `00`, `05` (3) | Raw keyboard polling while driving. Guarded by `gotKeyPoll`, with a fallback to `keyPressed` | Yes, it falls back |
| **PrintOMatic** | `00`, `08` (2) | Prints the diploma | Yes, if `findXtraFile` fails the print button just shouldn't work. Check `08` |
| `misc_x` XObject | `StartCD` (Mac only) | Install-copy on Mac | Not used on Windows |

Xtras are loaded with `openXLib(xtrasPath & name)` only when `xtraFileList` (a folder listing of `CD\Xtras\`) contains `"KeyPoll.x"` or `"PMatic.x"`.

## Cast persistence

- `save(castLib "data")` in `MulleGlobals` (the `00` cast) writes users, cars, piles and missions back into `data.cst`. **This is the main save mechanism.**
- `CastHandlerUtilities` creates new members in, copies members into, and saves other casts (plugin transfer from `HD\Plugins\*.cst` through the `tempPlug` slot; `set the fileName of castLib`).
- DirPlayer has to: (a) support `save castLib`, or at least keep the edits in memory, and (b) support changing `the fileName of castLib` at runtime.

## Other Lingo features in use

| Feature | Files | Remark |
|---|---|---|
| `puppetSound`, `sound(...)`, `soundBusy` | `00`, `04`, `10`, `12`, `86`–`88`, `LBSTART` | Multi-channel sounds; the intro waits on `soundBusy(2)` |
| cue points (`cupt` chunks) | most movies; 211 in `CDDATA` | Lip-sync and animation cues on sounds |
| `cursor` (custom bitmap cursors) | 9 movies | `CursorBH`, `CursorSpriteBH` |
| `keyPressed`, `the key` | 8 movies | Name entry in `10`/`13`; driving |
| `preloadMember`, `unloadMember`, `the freeBytes`… | 7 movies | Memory management; should be harmless |
| `puppetTransition` + transition members | several | D6 built-in transitions |
| `value()` / `do()` | 00 (14) and others | All game state is serialized Lingo lists in `STXT` fields |
| `alert`, `quit`, `halt` | many | `12` quits at the end |
| `the colorDepth` | `StartCD`, `04`, `06` | Asks for 8-bit |
| film loops, rich text (`RTE0-2`) | `10`, `08` | Rich text only in the diploma |
| **not used** | — | QuickTime, AVI, MCI, `getPref`/`setPref`, network, Shockwave Audio |

## Path and name handling

- Bare movie names in `go()`: `"03"`, `"unload"`, `"10"`, `the nextDir of gDir`.
- External cast references: `00.cst`, `data.cst`, `CDdata.cst`, `tempPlug.cst` vs files named `00.CXT`, `CDDATA.CXT` and so on.
- `PathGlobals.upperCase` uses a PC/Mac translation table for åäö, which is relevant for user names.
- Windows `\` delimiters are built by string concatenation (`the machineType = 256` branch). DirPlayer should report a Windows machineType, or the code switches to `:` paths and Mac Xtra names (`KeyPollFat`, `HiddenXtras`).
