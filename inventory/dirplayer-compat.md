# DirPlayer compatibility log

DirPlayer **v0.8.1** (tag, commit `7f632b4`), built from source in `third_party/dirplayer-rs` on branch `mulle-fixes`. All changes are in [`patches/dirplayer-0.8.1-mulle.patch`](../patches/dirplayer-0.8.1-mulle.patch). Rebuild and install them with `tools/build-dirplayer.sh`.

Tested 2026-12-11 in the Claude desktop browser pane (Chromium) against `game/` served by `tools/serve.py`.

## What works now

| Area | Status |
|---|---|
| Boot: `LBSTART` intro → `10` login | ✅ No boot shim needed (see "Fake movie path" below) |
| New user: type a name, then Enter | ✅ Creates `User<name>DB` and saves the data cast |
| Returning user: double-click a name in the list | ✅ Restores the save after a page reload |
| Intro (narration over the landscape pan, then Mulle at the junk pile) | ✅ Driven by score sounds and cue points |
| Garage `03`: Mulle's voice lines, doors | ✅ Wooden door → `02`. The big door → `04` is held back by game logic until the car has wheels |
| Junk yard `02`: sign arrows between piles, dragging a part to the shed door | ✅ |
| Sound: score sounds, `puppetSound`, the game's `Sound` object, cue points | ✅ |

**Not walked yet**: yard `04`, driving `05` (KeyPoll), destinations `82`–`94`, save/load car `06` (FileIO), diploma `08` (PrintOMatic), quit `12`, world chooser `18`. Getting there needs a car with wheels built in the garage.

## DirPlayer bugs found and fixed

Ordered roughly by when the game hits them.

| # | Symptom in Mulle Meck | Cause in DirPlayer | Fix (file) |
|---|---|---|---|
| 1 | `Symbol 'searchPaths' is not a built-in symbol` at startup | `the searchPath(s)` not implemented | Get/set a string list (`symbols/builtin.rs`, `movie.rs`, `mod.rs`) |
| 2 | `No built-in handler: getNthFileNameInFolder` (plugin scan) | Missing builtin | Returns `""`, meaning an empty folder, so no plugins (`handlers/manager.rs`) |
| 3 | `Cannot get castMember property size for sound` (the `Sound` object computes durations) | `the size` missing for sound members | Returns sample bytes (`cast_member/sound.rs`) |
| 4 | `No built-in handler: save` for `save(castLib "data")` | `save` on castLib missing | Writes every field/text member's **name, type and text** to `localStorage["dirplayer_castsave_<cast>"]`. Restored whenever the cast loads, which recreates members made at runtime and drops erased ones (`cast_lib.rs`, `datum_handlers/cast_lib.rs`, `manager.rs`) |
| 5 | Login freezes the VM ("Stack overflow … `MulleGlobals::save` ×500") | Inside a script that has its own `on save me`, D6 compiles `save(castLib "data")` as a **local call**. DirPlayer followed it into `MulleGlobals.save` again, recursing forever | A local call whose first argument is a castLib goes to the castLib method (`bytecode/flow_control.rs`) |
| 6 | Every movie reports `the movieName = "LBSTART.DXR"`. In `10` that triggers the dev auto-login "Jesper" and aborts `prepareMovie`, so `gSound` never exists: **no sound anywhere**, broken scene-transition sprites | The rewrite-mode fake movie path overwrote the file name on every `go(movie)` | Rewrite mode only fakes the directory and keeps the real file name (`player/mod.rs`) |
| 7 | `getChunk: invalid chunk range` with no users yet (`ScrollFieldBH.setText`) | `delete char 0 of ""` (from `delete char length(s) of s`) raised an error; Director treats it as a no-op | No-op (`bytecode/string.rs`) |
| 8 | Intro waits on the title screen forever after login | Score sound channels stored the member as **`u8` and dropped the castLib**. The intro sounds are members 287–289, which truncated to 31–33 (not sounds), so the cue points (`"Mulle"`, `"Cykla"`) never fired | `SoundChannelData { cast_lib: u16, cast_member: u16 }`. D5 and D6 parsers read both, and the trigger resolves `castLib`+member (`director/chunks/score.rs`, `player/score.rs`) |
| 9 | Sign arrows in `02` (and any sprite with `on mouseUp`) ignore clicks | The game hides the system cursor (`cursor 200`) and drags **sprite 115** (`CursorSpriteBH`, matte ink, hotspot on an opaque pixel) to the mouse every frame. DirPlayer gave the click to that front-most sprite. Hover events reached sprites below only because DirPlayer sends those to every overlapping sprite | A sprite with **no mouse handlers** whose registration point sits at the mouse is click-transparent (`player/score.rs`) |
| 10 | `getPos: not a list` in `SpriteAnimBH.setAnimLoc` (second junk pile) | `getPos` on a point or rect | Points and rects are searched like number lists (`handlers/manager.rs`) |

| 11 | Login screen: Mulle drawn huge with a tiny face pasted on his chest | D6 span defaults have "tween size" on. DirPlayer tweened the score's per-frame width/height (leftover authoring boxes, e.g. 275×311 → 78×109) onto **unstretched** bitmap sprites while Lingo swapped Mulle's body and head members | Size tweens apply only to stretched sprites (`player/score.rs` `apply_tween_modifiers`). Also added a `the stretch of sprite` getter |
| 12 | Login screen sometimes completely white (the cursor still visible) | Channel 113 is a 657×485 white **shape** cover (shapes always carry the stretch bit). `Dir.startMovie` swaps it to the 1×1 bitmap "Dummy". DirPlayer kept the stretched size, painting Dummy over the whole stage | On a member swap, a stretch bit is ignored when the sprite still has the outgoing member's own size (`player/score.rs`, member setter) |
| 13 | (found while debugging 12) Bitmaps from the previous movie could show up in the next one | The renderer's `reset_for_new_movie` (drops GPU textures cached by castLib+member) was never called | Called from `load_movie_from_dir` (`player/mod.rs`). Also invalidates the render-order cache after `begin_sprites` |
| 14 | Going out the left garage door to the yard (`04`) freezes the game; the console shows `Stack overflow - infinite recursion` in `startMovie` | `04.DXR` has two movie scripts defining `startMovie`: member 12 (the real one) and member 212 (`startMovie(gDir)`, a forwarder). Director takes the lowest member. DirPlayer keeps scripts in a hash map, so its "first" script was arbitrary. It picked 212, and `gDir` has no `startMovie`, so the call fell back to 212 again | Movie-script lookup walks each cast in member order (`CastLib::scripts_in_member_order`, used by `get_movie_scripts` and `movie_handler_ref` in `player/cast_manager.rs`) |
| 15 | Walking out to the yard shows two Mulles: one standing, plus one sitting in mid-air (the "Mulle in car" pose with no car) | `Dir.new` (run from `prepareMovie`) hides sprite 38 with `set the member of sprite 38 to "dummy"`. Director keeps a script's change for the life of the sprite. DirPlayer lost it three ways: (a) the D5-style per-frame update re-applied the Score's member every frame, even when the Score hadn't changed; (b) the "script wrote this" mark was used up by the first re-entry pass; (c) channel 38 has two spans starting on frame 1, and the skipped first entry still cleared the mark, so the second entry put member 245 back | `player/score.rs`: the per-frame update only rewrites a channel whose Score data differs from the last applied frame (`last_per_frame_update_frame`); the script-wrote mark is kept for the whole span and cleared only when the Score applies its properties or the span really ends |
| 16 | Driving off from the yard (`04` → `05`) shows "No built-in handler: loop(0)", the game stops, and every scene sprite is drawn at once: Mulle, hidden dialogs, etc. | Three things combined. (a) The yard's drive-off is a sprite behaviour's `exitFrame` calling `go(1, "05")`. DirPlayer mounted 05 straight away but then still ran the frame script, which was now 05's `loop(gDir)`. 04's `stopMovie` had already set `gDir` to 0, and 05's `prepareMovie` (which creates it) had not run yet. (b) Any script error called `stop()`, so 05's init sequence never ran and the scene was left half-built. (c) Separately, a sprite that the old movie's script had written (the garage sets sprite 6 to Mulle) kept that member when the new movie's span in the same channel began. 05's sprite 6 is "Dummy", so a standing Mulle was drawn over the map | `player/mod.rs`: stop the frame cycle when a behaviour's `exitFrame` has mounted a new movie, as the other eager-`go` paths already did. A script error now aborts only the failing handler and the movie keeps playing, as in a Director projector. Each distinct error message is reported once, and `break_on_error` defaults to off. `player/score.rs`: `Score::reset` clears the script-owned marks on every channel, so a new movie's Score always applies |
| 17 | Driving to the edge of the map does nothing: the car just stops, and only destinations on the first map (Figge's place) can be reached | At every step `CarDriving` calls `checkBorders`, which returns a point such as `point(-1, 0)`, and switches maps only `if listp(temp)`. In Director, `listp` is TRUE for a list, a rect or a point. DirPlayer returned TRUE only for lists | `listp` also accepts `Point` and `Rect` (`player/handlers/types.rs`) |
| 18 | In the junk yard, parts are "click to pick up, click again to drop" instead of press-drag-release | Grabbing a part blanks its sprite and a drag sprite follows the mouse. The release lands away from the pressed sprite, so it gets `mouseUpOutside`. The part is dropped by the movie script `on mouseUp` (`forceLetGo`). DirPlayer sent the outside release only to the pressed sprite, never as `mouseUp` to the frame and movie scripts, so the part stayed stuck to the cursor until the next click | `player/commands.rs` MouseUp: after an outside release, `mouseUp` also goes to the frame and movie scripts, unless a behaviour called `stopEvent` |
| 19 | The cursor feels laggy (an improvement over Director, not a bug fix) | The game's cursor is sprite 115, which `CursorSpriteBH` moves to `point(the mouseH, the mouseV)` in `exitFrame`. The movies run at 12 fps, so the cursor moved 12 times a second. Moving it on every mouse event and redrawing at screen rate still left it a frame or more behind the real mouse | DirPlayer spots a sprite that a script sets to the mouse position on consecutive frames (`mouse_follow_sprites`, recorded in `score.rs` `record_mouse_follow` before the unchanged-value shortcut). The last 32 mouse positions count as matches, because the mouse can move between the script reading it and writing the loc. The topmost such sprite with a bitmap of 128 px or less becomes the browser's own CSS cursor, built from its member, with white made transparent for matte and background-transparent inks and the hotspot at the reg point (`cursor.rs` `apply_follower_cursor`). The stage drawing leaves that sprite out (`hardware_cursor_sprite`, `rendering.rs`), so the OS draws the cursor with no lag. Other following sprites, such as the junk yard's drag sprite, are moved on each mouse event and redrawn at the next animation frame (`lib.rs` `mouse_move`). The game's own speed is unchanged. Limitation: the CSS cursor follows the stage's drawRect scale but not CSS zoom of the canvas (the prebuilt JS glue has no DOM size imports) |

### Not DirPlayer bugs (my mistakes while testing)

- Clicking the big garage door does nothing: that's the game. You can't drive out without wheels.
- The small left door (to the yard) ignores clicks while the mouse is over Mulle: `MulleShopBH.mouseEnter` shrinks the door's rect to nothing, and Mulle stands right next to it. Click the upper part of the doorway, above Mulle's head.
- The wooden door's hit area is the stage rect (474,12)–(568,166), further right than it looks. Ask the game with `put the rects of getAt(the screenObjects of gDir, N)`.

## Known gaps and oddities (not fixed)

- **Every sound starts twice.** Each `AudioBufferSourceNode.start` is logged twice. That's either DirPlayer's normal double-node setup or a real doubling (louder or phasing audio); I haven't listened to check.
- **FileIO in `06`** (save/load cars to `Bilar\`): not tested yet. DirPlayer has a FileIO emulation (`xtra/fileio`); where it stores files in the browser is still to be checked.
- **KeyPoll** (`05` keyboard driving) and **PrintOMatic** (`08`) are real `.x32` Xtras that DirPlayer can't load. The game checks for them first (`findXtraFile`). Expected result: arrow-key driving may not work, and printing is silently skipped.
- **Plugins** (`TEMPPLUG.CXT`, extra parts from `Plugins/`): `getNthFileNameInFolder` returns nothing, so the plugin import is skipped. The console logs `No cast def found … tempPlug.cct` (the CD's template is empty), which is harmless.
- `frameSound1` / `frameScript` aren't supported as properties (seen only from the debug console).
- An automated drag released instantly kept the part held until one more click. With a real mouse this is probably fine.

## Debug recipes

- Open `player/index.html#debug` for the debug studio. Its **Message** tab has a Lingo *Evaluate* box, and globals such as `gDir`, `gSound` and `gMulleGlobals` are readable there.
- The save lives in `localStorage["dirplayer_castsave_data"]`. Delete that key for a fresh game.
- Score sound dump: `python3 tools/score_sounds.py CD/MOVIES/10.DXR`. It applies the VWSC delta frames and reads channels 3–4 as `castLib:i16, member:i16`.
