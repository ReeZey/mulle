# Boot flow

## 1. `Mulle32.exe` → embedded `StartCD.dir`

Source: `extracted/StartCD/*.ls`. On Windows:

1. Colour check: quits below 8-bit and warns above it. The game is 8-bit palette based, 640×480.
2. `getCDPath()`: probes `B:\data\Mulle.ico` … `Z:\data\Mulle.ico` with FileIO. The first hit becomes `gCDPath = "<D>:\"`. With no hit it alerts "Kontrollera att Mulle Meck sitter i din CD-ROM läsare!" and quits.
3. Refuses to run if `the moviePath` is on the CD.
4. `gHDPath = the moviePath` (the install dir), `gHelpFile = gCDPath & "MulleBil.hlp"`, `gTempCast = "data.cst"`.
5. `the searchPath = [gCDPath&"Movies", gHDPath&"Data", gHDPath&"Plugins"]`
6. `go(1, gCDPath & "Movies\LBstart")`

On the Mac, the HD path is `<boot>:Levande:Mulle Bil:`. If `data.cst` is missing it is copied there from the CD.

## 2. `LBSTART.DXR`

Plays the intro while `soundBusy(2)`, then `go(1, "10")`. The "Leave" marker allows skipping.

## 3. `00.CXT` → `PathGlobals.new()` (path setup, run by the framework)

```
if voidp(gCDPath):            # launched without StartCD, e.g. in authoring
    CDPath = HDPath = the moviePath
    pluginPath = <root>\Levande\MulleBil\Plugins\
    carPath    = "c:\levande\mullebil\bilar\"
    helpFile   = CDPath & "MulleBil.hlp"
else:
    CDPath = gCDPath ; HDPath = gHDPath
    pluginPath = HDPath & "Plugins\" ; carPath = HDPath & "Bilar\"
xtrasPath = CDPath & "Xtras\"
the searchPaths = [CDPath & "Movies\", pluginPath, HDPath & "data\"]
xtraFileList = getNthFileNameInFolder(xtrasPath, 1..)   # used to decide whether KeyPoll/PrintOMatic exist
```

**What this means for DirPlayer:** we can skip `StartCD.dir` entirely by providing these globals *before* `00`'s framework runs. Without them, the fallback uses `the moviePath` (= `Movies\`) as the CD root, so `searchPaths` would become `Movies\Movies\` and `Movies\data\`. That breaks unless the player falls back to the movie's own folder. The simplest fix is a small boot shim that sets:

| Global | Value |
|---|---|
| `gCDPath` | path of the `CD/` root (with trailing delimiter) |
| `gHDPath` | writable "install" dir holding `Data/data.cst`, `Plugins/`, `Bilar/` |
| `gHelpFile` | `gCDPath & "MulleBil.hlp"` (help won't open in DirPlayer anyway) |

and then calls `go(1, "LBstart")`.

## 4. `10.DXR`

Sets `WhereFrom = "10"`, imports plugin casts if there are any, and shows the user list from the `data` cast. After login the player goes to the garage (`03`).
