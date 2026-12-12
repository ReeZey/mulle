# Mulle Meck in DirPlayer

Notes, tools and a patched [DirPlayer](https://github.com/igorlira/dirplayer-rs) build for playing the 1997 Director 6 game *Bygg bilar med Mulle Meck* in a browser.

**The game itself is not in this repository.** You need your own copy of the disc. Put its contents in `game/` as described in [inventory/dirplayer-plan.md](inventory/dirplayer-plan.md).

| Path | What it is |
|---|---|
| `inventory/` | Findings about the game, plus [dirplayer-compat.md](inventory/dirplayer-compat.md): the DirPlayer bugs found and fixed |
| `patches/dirplayer-0.8.1-mulle.patch` | DirPlayer fixes for the game, against upstream v0.8.1 (`7f632b4`) |
| `patches/dirplayer-0.8.1-native.patch` | On top of that: DirPlayer without a browser (storage, sound, text and frame-loop changes) lazy cast loading (images and sounds read from disk when used), and optional image formats for a smaller binary |
| `native/` | Native front end at 3DS resolution, a first step toward an Old 3DS port (see [inventory/3ds-port.md](inventory/3ds-port.md)) |
| `player/` | Prebuilt DirPlayer web player with the patch applied |
| `tools/` | Python helpers, `serve.py` (local server) and `build-dirplayer.sh` |
| `play.html` | Start page that adds the game to DirPlayer's recent-movies list |
| `preview-3ds.html` | Live preview of the game at 3DS resolution (see [inventory/3ds-preview.md](inventory/3ds-preview.md)) |

## Run it

```bash
python3 -I tools/serve.py 8642
```

Then open <http://localhost:8642/play.html>.

Or run it natively, without a browser, at 3DS resolution (needs Rust and SDL2):

```bash
cd native && cargo run --release
```
