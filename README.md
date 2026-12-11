# Mulle Meck in DirPlayer

Notes, tools and a patched [DirPlayer](https://github.com/igorlira/dirplayer-rs) build for playing the 1997 Director 6 game *Bygg bilar med Mulle Meck* in a browser.

**The game itself is not in this repository.** You need your own copy of the disc. Put its contents in `game/` as described in [inventory/dirplayer-plan.md](inventory/dirplayer-plan.md).

| Path | What it is |
|---|---|
| `inventory/` | Findings about the game, plus [dirplayer-compat.md](inventory/dirplayer-compat.md): the DirPlayer bugs found and fixed |
| `patches/dirplayer-0.8.1-mulle.patch` | All DirPlayer changes, against upstream v0.8.1 (`7f632b4`) |
| `player/` | Prebuilt DirPlayer web player with the patch applied |
| `tools/` | Python helpers, `serve.py` (local server) and `build-dirplayer.sh` |
| `play.html` | Start page that adds the game to DirPlayer's recent-movies list |
| `preview-3ds.html` | Live preview of the game at 3DS resolution (see [inventory/3ds-preview.md](inventory/3ds-preview.md)) |

## Run it

```bash
python3 -I tools/serve.py 8642
```

Then open <http://localhost:8642/play.html>.
