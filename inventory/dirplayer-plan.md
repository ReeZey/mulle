# Running it in DirPlayer

Status 2026-12-11: **playable from boot through login, save/restore, intro, garage and junk yard.** The rest of the loop isn't walked yet. Details and every fix are in [dirplayer-compat.md](dirplayer-compat.md).

## How to play

```bash
python3 -I tools/serve.py 8642
```

Then open <http://localhost:8642/play.html> and follow its link, or open `http://localhost:8642/player/index.html` and double-click the **LBSTART.DXR** recent entry (`play.html` creates it). Add `#debug` to the player URL for the debug studio.

- New player: click the empty name board, type a name, press Enter.
- Returning player: **double-click** your name in the list.
- The save is kept in the browser (`localStorage`, key `dirplayer_castsave_data`). Delete the key to start over.

## What is set up

```
game/                     served at /game/ ; the movie is opened with fake path game/LBSTART.DXR
  Movies/*  → ../../CD/MOVIES/*   (symlinks; the disc stays untouched)
  Xtras/*   → ../../CD/XTRAS/*
  MulleBil.hlp → ../CD/MULLEBIL.HLP
  Data/data.cst              writable copy of CD/DATA/DATA.CST (clean save template)
  Data/data.cst.hejsan-backup  the played save from the old HD install
  Plugins/  Bilar/           empty
player/                   DirPlayer 0.8.1 web build (from the AppImage's app.asar), with:
  static/js/main.*.js         autoplay on by default; wasm-bindgen hash names updated
  static/media/vm_rust_bg.*.wasm  replaced by the patched build
third_party/original-player-0.8.1/   untouched originals of those two files
third_party/dirplayer-rs/            source clone, branch mulle-fixes (tag v0.8.1 + patch)
patches/dirplayer-0.8.1-mulle.patch  the same changes as a patch
patches/dirplayer-0.8.1-native.patch native-build changes on top (see 3ds-port.md)
play.html                 writes the recent-movie entry into localStorage
tools/serve.py            static server for the project root (127.0.0.1 only):
                          case-insensitive names, backslash paths, .cst/.cct→.cxt and
                          .dcr/.dir→.dxr fallbacks, /game/ misses searched by basename in
                          Movies/Data/Plugins, no-store caching, PUT allowed only under game/
tools/build-dirplayer.sh  cargo build (wasm32) + wasm-bindgen + install into player/
tools/score_sounds.py     dumps score sound channels (castLib, member) per frame
```

### Why no boot shim was needed

`00.CXT`'s `PathGlobals.new` falls back to `the moviePath` when `gCDPath` is VOID (see [startup-flow.md](startup-flow.md)). The player loads `game/Movies/LBSTART.DXR` with the **fake movie path** `game/LBSTART.DXR`. So `the moviePath` is `game/`, and the game's own `Movies\`, `Data\` and `Plugins\` joins resolve under it. DirPlayer requests linked casts as `.cct` (`00.cct`, `data.cct`, …), and `serve.py` maps those to the real `.CXT`/`.cst` files.

## Next steps

1. Build a car with wheels in the garage, then walk `04` → `05` → a destination `82`–`94` → back. Log what breaks in `dirplayer-compat.md`.
2. `06` save/load car: check where DirPlayer's FileIO emulation puts `Bilar\` files.
3. `05` driving without KeyPoll: see whether the game falls back to `keyPressed`/`keyDown`, or needs a small KeyPoll stand-in in DirPlayer.
4. Check the "every sound starts twice" observation by ear.
5. Optional: send fixes 5–10 in `dirplayer-compat.md` upstream to dirplayer-rs. They're general Director-compatibility bugs.
