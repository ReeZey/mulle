# Toward an Old 3DS port: the native build

Status 2026-12-11. The goal is DirPlayer running Mulle Meck on an **Old 3DS**: an ARM11 at 268 MHz, about 64 MB of RAM for the application, and a PICA200 GPU. The first step is done: **DirPlayer now runs without a browser.** `native/` is a desktop front end that shows the game the way the 3DS bottom screen would (320×240), takes the mouse as the stylus, and plays sound through its own mixer. It also measures how far the game is from Old 3DS limits. The second step, lazy cast loading, is also done: the live heap went from **645 MiB to 31 MiB** (peak 41 MiB) on the route to the junk yard. Images and sounds now stay on disk until a scene uses them. The third, shrinking the binary, took it from 19.2 MB to **9.3 MB** with no loss of speed.

## Run it

```bash
cd native && cargo build --release
./target/release/mulle-native            # window, 3× scale; `play 2` for 2×
```

- Mouse = stylus. The stage is 640×480 and the screen 320×240, so a tap lands at 2× coordinates. Keyboard for the name and the arrow keys.
- F1 switches between nearest and smooth scaling of the window, F2 prints memory use, F12 saves a 320×240 screenshot.
- Needs SDL2 and the `game/` folder from [dirplayer-plan.md](dirplayer-plan.md). `MULLE_GAME` and `MULLE_FONT` override the paths.
- Saves go to `game/Save/` (one JSON file per key, written atomically). It's the same data the browser keeps in `localStorage`. The game writes them only at login, when leaving the car album after saving a car, and on its own quit (`killall()` kills `gMulleGlobals`, which saves). So closing the window, START on the 3DS, and closing from the HOME menu run that quit (`stopMovie()`, `killall()`) first; otherwise everything since login was lost.
- `MULLE_BITMAP_CACHE_MB` sets the budget for decoded images (default 16).
- The stage is redrawn incrementally (see "Redrawing only what changed"). `MULLE_DAMAGE=0` redraws every frame in full; `MULLE_DAMAGE_CHECK=1` also renders each frame in full and reports frames that differ (images of the first five go to `MULLE_DAMAGE_CHECK_DIR`); `MULLE_DAMAGE_LOG=1` prints why each full redraw happened, `=2` also the rects of partial ones. Headless runs end with a count of full, partial and unchanged frames.

Headless mode runs a script and reports timings and memory. Coordinates are 3DS bottom-screen pixels:

```bash
./target/release/mulle-native headless --shots out --script walk.txt
```

| Command | Effect |
|---|---|
| `step N` | Run N frames in real time (sound and Lingo timers use clocks) |
| `click X Y` | Tap at screen pixel (X, Y) |
| `type TEXT`, `key enter/backspace/left/right/up/down` | Keyboard |
| `shot NAME` | Save the 320×240 screen as `NAME.png` |
| `eval EXPR` | Evaluate Lingo |
| `sound` | Busy sound channels, with cue-point state |
| `dblclick X Y` | Double tap |
| `move X Y` | Move the pointer; negative values leave the stage |
| `slow MS` | Stretch every later frame to at least MS milliseconds (also `MULLE_SLOW_MS`), to play at 3DS speed |
| `state` | Frame and player flags (playing, paused, pending movie init, handler depth, transition hold) |
| `mem`, `memreport`, `heapsites`, `peaksites` | Memory: RSS and live heap (now and peak); DirPlayer's big users, including the image cache; source locations of live allocations ≥ 64 KiB, now or at the highest peak so far (the last two need `MULLE_HEAPPROF=1`) |

`MULLE_CLOCK_AUDIO=1` gives headless runs a sound sink that plays in real time, so sounds and cue points take as long as on a device. `cargo build --release --features local-executor` runs the VM on the same single-threaded async executor as the 3DS build.

`cargo run --release --example diskcheck -- FILE...` parses each Director file twice, from memory and from disk, and checks that every disk-backed image and sound holds the same bytes. All 27 files on the disc match.

## What works natively (checked with headless scripts)

Boot → Levande Böcker splash → login (new player: tap the name board, type, Enter; the save is written) → title with narration → the intro's landscape pan, driven by the "cykla" cue point → sunset scene → garage `03` → wooden door → junk yard `02`.

The same route renders identically with an image budget of 0 MB (every image re-read from disk once it leaves use), apart from the dog's idle animation, which differs between any two runs because it follows the wall clock.

Not checked: whether the sound is right by ear (the mixer runs and the cue points that depend on its clock fire), double-click login of a returning player, dragging parts, and everything past the junk yard.

## DirPlayer changes for native builds

These are in [`patches/dirplayer-0.8.1-native.patch`](../patches/dirplayer-0.8.1-native.patch), which applies on top of `dirplayer-0.8.1-mulle.patch`. The browser build still compiles with both applied (`cargo check --target wasm32-unknown-unknown`). The prebuilt `player/` has not been rebuilt or retested.

| Area | Change |
|---|---|
| Host services | `src/platform.rs`: key/value storage (localStorage in the browser, files on native) for `save castLib` and prefs, a host file resolver for native reads, and `TextMeasure` (Canvas2D in the browser, an estimate on native) |
| Sound | `src/player/native_audio.rs`: native look-alikes for the Web Audio types `sound_channel.rs` uses (context, buffer, source, gain, panner, `ended` callbacks), on a small software mixer with a pluggable `AudioSink`. All of DirPlayer's sound logic (cue points, loops, `soundBusy`, playlists) is reused unchanged. MP3 sounds return an error natively, but Mulle Meck has none |
| Frame loop | The browser loop's post-frame work (the `idle` event, the sound tick, `cuePassed` dispatch, tempo refresh) moved into `run_frame_epilogue()` / `refresh_tempo_after_frame()`, so native hosts run it too. Without it no cue point ever fired and the intro hung on the title |
| Logging | 52 direct `web_sys::console::*` calls now go through the `console_log!/warn!/error!` macros. The direct calls abort a native build |
| Text | `measure_text_native_styled`, `render_native_text_to_bitmap_with_caret` and `charPosToLoc` measurement have native fallbacks. The system bitmap font loads from a PNG file (`install_system_font`). A font the movie names but doesn't embed (the game's fields are Times 24) used to fall back to the 5×7 system font at every size; `src/player/font/ttf_native.rs` now rasterizes Liberation Serif/Sans (`install_ttf`, via `ab_glyph`) at the requested size into an ordinary bitmap-font atlas, built on first use in `get_or_load_font_with_id` and kept. Drawing, measuring, wrapping and hit-testing work on it unchanged. `MULLE_TTF=0` turns it off in `native/` |
| Movie events | `prepareMovie`/`startMovie`/`stopMovie` go to the movie script first, as in Director (`player_invoke_movie_event`); the diploma's `gDir` object had swallowed its own `startMovie`, leaving `returnTo` empty, so Stäng tried to open `.DXR` |
| Clock | `platform::now_ms()` replaces `js_sys::Date::now()` (the road's `updateStage` panicked natively) |
| Storage | `storage_set` writes a `.tmp` file and renames it; the 3DS can't rename onto an existing file, so it removes the old one first |
| Keyboard | `keyboard_events::editable_text_at(x, y)`: the text of the editable field under a point, for hosts with an on-screen keyboard |
| Diagnostics | `src/player/mem_report.rs`, plus `BitmapManager::usage_by_depth` / `cache_stats` and `SoundChunk::data_len` |
| Incremental redraw | `src/rendering_damage.rs` (`StageDamage`), with hooks in the stage renderer's sprite loop (`begin_channel`), `copy_pixels_with_params` (`clip_copy`) and `BitmapManager::content_version`. See "Redrawing only what changed" |

The front end drives the VM through the native test harness (`TestPlayer`). It calls `run_single_frame` + `run_frame_epilogue` at the movie's tempo, and yields to the async executor every frame, because spawned tasks such as sound decoding only run while the main future is pending.

### Memory (lazy cast loading)

Each change is general (no Mulle-specific code). Each was measured on the headless route to the junk yard:

| Change | Live heap after |
|---|---:|
| Before | 645 MiB |
| **Key table duplicates.** A KEY* table reserves more slots than it uses, and the spare slots hold stale copies of live entries. `00.CXT` lists one bitmap 519 times, and a `CDDATA` sound gets 911 children. Each copy became another child chunk: 149 MB of copies of one 288 KB image. Exact duplicates are now dropped when the table is read (`key_table.rs`) | 282 MiB |
| **Raw chunk copies.** Parsing left a raw copy of every chunk it read in `cached_chunk_views` (40 MB for `CDDATA`). Only the browser's chunk inspector reads them, so native builds drop them after parsing (`platform::KEEP_RAW_CHUNK_VIEWS`) | |
| **Net task bytes.** A movie or cast file's bytes stayed in its finished net task forever. `NetManager::release_task_data` frees them once parsed. The task still reports done, with its size, and loading the same URL again re-fetches it | 173 MiB |
| **Images of unloaded casts.** A bitmap member's image is a slot in the `BitmapManager`, so dropping the member leaked the pixels. On `go to movie` the old casts were also parked in `retired_cast_libs`, with all their members, for the sake of their scripts. Now `CastLib::release_bitmaps` frees the images, and retired casts keep only their scripts | 127 MiB |
| **Images decode on first use.** A cast bitmap is registered as a `LazyBitmap` (its BITD bytes plus decode parameters) and decoded when first drawn or read. The decode goes into a cache that `trim_cache` keeps under a budget at the end of each frame. The budget is unlimited by default (the browser), and the native front end sets 16 MB. Palette fix-ups after load no longer decode anything. The renderer builds sprite mattes with `prepare_matte` instead of taking mutable access, which used to pull every drawn image out of the cache and bump its version each frame | 107 MiB |
| **Media stays on disk.** `platform::ByteSource` gives random access to a file (in memory, or a `FileSource` on disk). `read_director_file_from_source` reads only the header and memory map up front and other chunks as they are parsed. Members' `BITD` and `sndS` data become `MediaBytes::Disk` ranges, read when an image is decoded or a sound starts. The native net layer no longer reads Director files, it records their path (`file_backed`), and the movie and cast loaders parse straight from disk | **31 MiB** |

The slowest frame on the route (a movie switch) went from 354 ms to 55–130 ms, because loading a cast no longer decodes every image in it.

**Shared casts are parsed once.** Every movie links the same external casts (`00`, `data`, `CDdata`), and `CastLib::preload` keeps parsed files in `dir_cache`. It stored them under the resolved URL (natively `…/Movies/Movies/00.cct`) but looked them up under the requested name (`…/Movies/00.cct`), so every switch read and parsed them again: about 25 ms of a 30–50 ms switch, 18 ms of it `CDdata` (1129 members). The cache is now keyed by the requested name. Switches after the first take 10–26 ms (was 31–50), memory is the same, and the five screens of a garage → door → junk yard → road route are pixel-identical.

### Binary size

Stripped x86-64 sizes of `mulle-native`, measured on the junk-yard route:

| Build | Size | Stage compositing (median) |
|---|---:|---:|
| Before | 19.2 MB | 8.6 ms |
| Fat LTO, one codegen unit, `panic = "abort"`, opt-level 3 | 9.5 MB | 8.3 ms |
| Plus dependencies at opt-level `z` (the release profile now) | **9.3 MB** | 8.4 ms |
| Everything at opt-level `s` (`--profile small`) | 6.8 MB | 10.3 ms |
| Everything at opt-level `z` | 5.9 MB | 11.7 ms |

- **The `image` crate came with every format.** That included an AVIF encoder (`rav1e`, 1.7 MB), plus EXR, TIFF, WebP and a thread pool. DirPlayer only uses PNG, JPEG, GIF and BMP. The other formats are now behind the default `all-image-formats` feature, so the browser build is unchanged. The native front end turns default features off.
- **`panic = "abort"`** removes the unwinding machinery. Only two places in DirPlayer caught a panic, both from `StringChunkType::from` on a symbol that came from Lingo. They now use `StringChunkType::try_from_symbol`. Those catches never worked in the browser, where wasm panics abort, so this also fixes an abort there.
- **What's left** (7.7 MB of functions): 6.4 MB is DirPlayer. About 1.3 MB of that is Shockwave 3D and physics, which Mulle never uses: 3D objects and members, W3D parsing, PhysX and Havok. JavaScript-syntax Lingo is another 146 KB. These types run through the cast-member and datum enums, the event loop and the renderer, so a feature gate would take hundreds of lines of `cfg` and stub modules that drift from upstream. It's left for when the ARM build shows whether the space is needed.
- **Opt-level `s` or `z`** would save another 2.5–3.4 MB, but compositing is already the slowest part on the ARM11, so the release build stays at 3.

## Measured against the Old 3DS (desktop: Ryzen 9 5900X, one core)

| Resource | Measured | Old 3DS budget | Verdict |
|---|---|---|---|
| Memory on the route to the junk yard | **31 MiB live heap, peak 41 MiB** (RSS 63 MiB). Was 645 MiB before lazy loading | ~64 MB, all-in, code included | Fits if the binary shrinks (below) |
| Lingo per frame | 0.26 ms median, 0.6 ms p95 | 83 ms at 12 fps | Fine even at 30–60× slower |
| Stage compositing per frame (640×480, 32-bit, software) | 8.6 ms median, 11 ms p95 | 83 ms | Estimated 250–500 ms on the ARM11: 3–6× over |
| Downscale to 320×240 | ~0.6 ms | — | Small |
| Movie switch (load and link casts) | 10–26 ms, the first 35–110 ms (was 340–830 ms) | — | Estimated a few seconds on the ARM11, plus SD card reads |
| Binary (x86-64, stripped) | **9.3 MB** (was 19.2 MB); 6.8 MB with `--profile small` | Code shares the 64 MB | With the 41 MiB peak heap, about 50 MB of 64. The ARM size is still to be measured |

The ARM11 figures are estimates (a 268 MHz in-order ARM11 against a ~4.9 GHz Zen 3 core, roughly 30–60× slower for this code), not measurements. They should be replaced by real numbers from a 3DS build.

### What is left in memory (at the junk yard)

The live heap at the end of the route is 31 MiB, with a peak of 41 MiB during movie switches. Decoded images are 0.5 MiB (20 in the cache) and sounds hold nothing until they play. Most of the rest is many small allocations: member records, scripts and their name tables, the symbol table, and the parsed score and cast index of each linked file. The largest single item is 8 MiB allocated while parsing the current movie, probably score data, which has not been looked at yet.

## The 3DS build (`n3ds/`)

`n3ds/` is the 3DS front end (crate `mulle-3ds`, ctru-rs, target `armv6k-nintendo-3ds`). It plays on the bottom screen and prints status and timings on the top screen.

Build (devkitPro, nightly Rust with `rust-src`, `cargo-3ds`):

```
cd n3ds && cargo 3ds build --release    # target/armv6k-nintendo-3ds/release/mulle-3ds.3dsx
```

SD card layout (your own copy of the game, as for `native/`; copy `game/` with symlinks followed, e.g. `cp -rL`):

| Path | What |
|---|---|
| `/3ds/mulle/mulle-3ds.3dsx` | the app |
| `/3ds/mulle/game/` | the game folder (`Movies/`, `Data/`, …); saves go to `game/Save/` |
| `/3ds/mulle/charmap-system.png` | `native/assets/charmap-system.png` |
| `/3ds/mulle/LiberationSerif-Regular.ttf`, `LiberationSans-Regular.ttf` | `native/assets/` (SIL OFL, `LICENSE-Liberation.txt`); without them text in system fonts is tiny |
| `/3ds/mulle/log.txt` | written by the app: warnings, boot line, status every 5 s. Buffered; flushed on errors, status lines, `[PANIC]`, `[OOM]` (a failed allocation, with the live heap) and exit |
| `/3ds/dspfirm.cdc` | DSP firmware for sound, dumped from your own console (DSP1); without it the app runs silent |

Controls: touch = mouse (double tap = double click), D-pad = arrow keys, A = Enter, B = Backspace, X = system keyboard (typed at the caret), R = toggle a 1:1 view around the last tap (circle pad pans; for reading small text), START = quit. Tapping an editable field (a new player's name, a car's name) opens the system keyboard on its text; OK replaces the field's text through key presses, so the game's key scripts see each key. Before each tap the pointer hovers on the spot for one frame, because the album and camera ignore a click that "dragged in". When the stylus lifts, the pointer moves off the stage one frame after the release, so the game's hand cursor and rollovers (doors that open on hover) go away, as when a mouse leaves the window. On the road (`05`) it stays put, because the car steers toward the pointer.

Login: a returning player **double-taps** their name; one tap only copies it into the name board. A new player taps the empty board, presses X, types, and presses A.

How it is put together:

- `vm-rust/src/rt.rs`: async-std on desktop and wasm. On Horizon it is a single-threaded `async-executor` plus `async-channel` and `async-lock`, with sleep and timeout futures. All `async_std::` paths in vm-rust go through `crate::rt::`.
- `rt::AtomicU64`: a mutex-backed stand-in where the target has no 64-bit atomics (the ARM11).
- `n3ds/vendor/`: `radium` 0.7 (declares no 64-bit atomics for the 3DS) and `binary_rw` 4.1 (reads `isize`/`usize` by pointer width, not only on wasm32).
- `Cargo.lock` pins ctru-rs, ctru-sys and pthread-3ds to ctru-rs `53883e1`. Later master enables `allocator_ext`, which current nightlies removed. A `rev =` in `Cargo.toml` would split ctru-sys into two copies.
- Panics unwind: cargo-3ds builds std with `-Z build-std=std,test`, which leaves out `panic_abort`.
- Input is read on a thread at a higher priority than the player, every 4 ms, so taps shorter than a frame still arrive. Each press and release gets a frame of its own, except a double tap's second press, which follows the first release at once, so `the doubleClick` (two presses within 500 ms) still holds at low frame rates.
- Sound: DirPlayer's mixer → `AudioSink` → one NDSP channel at 32728 Hz, through six 1024-frame buffers in LINEAR memory.
- The image cache budget is 8 MiB.

### Memory split

libctru divides the application's free memory between its normal heap, where Rust allocates, and a "linear" heap for buffers the GPU and DSP read. Left alone, it gives the linear heap half and caps the normal heap at 24 MB. `n3ds` sets `__ctru_linear_heap_size` to 6 MiB, which covers the framebuffers and sound buffers (about 1 MB), and the heap gets the rest. The boot line in `log.txt` shows the split.

On a real Old 3DS that is roughly 46 MiB of heap instead of 24. Azahar gives a directly launched `.3dsx` more memory than real hardware: 81.5 MiB of heap with this split, and about 56 MiB with the default one.

### Measured in Azahar (Old 3DS mode, 268 MHz)

| | Live heap (peak) | Stage compositing | Frame rate |
|---|---|---|---|
| Launcher (`LBSTART`) | 4.4 MiB (5.9) | 6–27 ms | 12 fps |
| Login screen over the garage | 21.4 MiB (25.3) | 88 ms | 9.3 fps |
| Intro (cycling to the garage) | 27.8 MiB (34.0) | 86–105 ms | 8–9 fps |
| Scenes in play (player's session) | 24–27 MiB | 32–39 ms | 11–14 fps |

The login screen went from 1030 ms to 88 ms of compositing. All of it came from generic renderer changes in `bitmap/drawing.rs`, found with a temporary per-sprite timer on the 3DS:

- `copy_pixels_with_params`, 8-bit → 32-bit fast path: for unscaled, unrotated, unflipped blits at full blend without colorize, with inks 0, 2, 36 and 8. Every sprite of an 8-bit movie drawn onto the 32-bit stage takes it. It uses the same transparency rules as the general loop, applied row by row with a 256-entry RGBA table: ink 0 tests the mask image, inks 2/36 the background color, ink 8 the matte. The 640×480 background went from 83 to 11 ms.
- The general per-pixel loop maps destination to source in integers whenever the blit is unscaled, unrotated and unflipped. That gives exactly the f64 mapping's result, without two `floor()` calls per pixel; those are library calls on the ARM11. This covers every ink and source depth. The login screen's ink-36 shape (159 ms) is drawn through a temporary 32-bit image and took this loop.
- `clear_rect` and opaque `fill_rect` on 32-bit images fill rows directly.
- The edge flood fill for matte sprites is cached, keyed on a content hash, size, `version`, palette and matte color, with a 2 MB cap.

The 2×2 downscale in the front end uses shifts. The ARM11 has no divide instruction.

Desktop frames on the route are pixel-identical except for animation frames picked by the clock (lip sync, gestures, the dog). Desktop compositing went from 9.8 ms to 1.9 ms. Azahar's CPU timing is approximate, so real hardware will differ.

### Frame time on hardware

The 3DS build writes a breakdown of each frame to `log.txt` every 5 s: average milliseconds per frame in `input` (tap and key handlers), `tasks` (async tasks and timeouts), `frame` (`run_single_frame`: the score and frame scripts), `idle` (the idle event, sound channels, cue points), `audio` (mixing), `stage` (compositing), `blit` (stage to framebuffer), `swap` and `wait` (time left before the tempo's next frame), largest first, then the same for the slowest frame of the period. `wait` near 0 means the frame is over budget.

Mulle Meck's tempo is 12 fps (15 in the junk yard), so 83 ms is the whole budget. Measured on an Old 3DS (2026-12-21), before incremental redraw:

| Scene | fps | stage | frame Lingo | input | blit | audio |
|---|---|---|---|---|---|---|
| Garage `03` | 7.7–9 | 44–48 | 23–33 | 17–21 | 19 | 4–7 |
| Junk yard `02` | 6–12 | 37–60 | 19–30 | 0–42 | 19 | 4–6 |
| Road `05` | 7.6–8.7 | 32–41 | 50–59 | 3–5 | 19 | 4 |
| `12` | 11.4 | 18–27 | 1–7 | 0 | 19 | 2 |

Not fixed yet: frame Lingo is 100–200× its desktop time (the road worst), taps cost 150–900 ms, and the first frames of a movie (loading it) take 5–24 s. On hardware the blit costs 19 ms (6 ms in Azahar).

### Redrawing only what changed

`StageDamage::render` (`rendering_damage.rs`) replaces `render_stage_to_bitmap` in both front ends. It keys every sprite the renderer would draw (member, the sprite properties that affect drawing, the concrete rect, and the member's content: a bitmap's `content_version`, a shape's `ShapeInfo`, a field's text, style and selection). Sprites whose key changed, appeared or left mark their old and new rects. Only those rects are cleared and redrawn, by the ordinary renderer: sprites missing the rect are skipped, and unscaled, unrotated, unflipped copies onto the stage are trimmed to it. Other draws (text, scaled bitmaps) are drawn whole and what they wrote outside the rects is put back from the previous frame. Text members, film loops, buttons and a focused field (its caret blinks on the clock) are redrawn every frame. Trails, rotation, skew, quads, palette or background changes, a damaged area over 60% of the stage, or a copy that should have clipped but didn't, give a full redraw. The 3DS front end copies only the damaged screen pixels, this frame's and the last frame's, since the bottom screen is double buffered; a view change or a gap over 500 ms (system keyboard, HOME menu) copies everything.

Checked with `MULLE_DAMAGE_CHECK=1` on five headless routes (login and intro; garage, junk-yard piles and back; garage, yard `04` and road `05` with a finished car; a new player typing a name; dragging parts in the junk yard): 5846 frames, all identical to a full redraw. Two bugs it found: overlapping rects drawn in separate passes, and a scaled sprite (drawn whole) painting over an earlier pass's rect; rects sharing such a sprite are now merged.

In Azahar the login screen went from 23 ms stage and 6 ms blit to 5 ms and under 1 ms, and the junk yard runs at 13–22 ms stage and 2–5 ms blit. Not yet measured on hardware.

### Loading the road (movie `05`)

The player's first session ran out of memory entering the road, with about 56 MiB of heap in Azahar. On the desktop, with the player's save (`peaksites` profiles the allocations live at the highest peak):

| | Live heap on the road | Peak while loading it | Peak on the junk-yard route |
|---|---|---|---|
| Before | 33 MiB | 48.5 MiB | 40.6 MiB |
| After | 28 MiB | 38.9 MiB | 35.9 MiB |

Two DirPlayer fixes:

- **Freed chunk slots read as whole files.** Some key-table entries point at memory-map slots that were freed, with offset 0. There the "chunk header" is the file's RIFX header, whose length is the whole file. On the disk-read path, each such `THUM` or `ediM` lookup read all of `00.CXT` (5.4 MB) or `05.DXR` (6.6 MB) and kept three copies before the parser rejected it. The type is now checked on the 8-byte header first. Disk reads also no longer go into `cached_chunk_views`, which held a second copy of every chunk during a parse.
- **Large member kinds are boxed** (`Text`, `Button`, `FilmLoop`, `Font`, `Shockwave3d`, Havok and PhysX). An enum is as big as its largest variant, so every member, bitmaps included (44 B), took 1976 bytes. Now a member takes 256. The members map is also sized once per cast instead of growing by doubling.

`diskcheck`: all 2208 members in the 28 disc files read the same from disk as from memory.

### Clicks during a scene change

Tapping the garage's back door several times before the walk-out finished left the junk yard frozen on a small door picture (frame 1, no Lingo running). The garage's last frame calls `go("j<pile>", "02")` from inside its `exitFrame`, so DirPlayer mounts the junk yard at once and runs its `prepareMovie`/`startMovie` only after that handler returns. Taps and sound cue points in that window reached the junk yard's scripts before `gDir` existed (the `Cannot get int property spriteList` / `overDoor` errors in the log), and the playhead stayed on frame 1 instead of the `j` label.

Fix: no input, queued event or `cuePassed` reaches a movie whose init is pending (`player_is_playing`, and the cue drain in `run_frame_epilogue`), as in Director. Headless check at 180 ms frames with clock audio: 25 taps on the door now reach frame 2 with `gDir` set, the same as one tap; it froze on frame 1 before. Confirmed by playing in Azahar (Old 3DS mode).

## What an Old 3DS port needs, in order

1. ~~**Lazy cast loading.**~~ Done; see "Memory" above. What remains: find out what the 8 MiB block from parsing a movie is (probably the score); trim the small allocations; measure the decoded sound buffers while long sounds play (the mixer keeps samples as `f32`, twice the 16-bit size); and check the peak in scenes past the junk yard, which haven't been visited natively yet.
2. **Rendering on the 3DS GPU.** DirPlayer already has a renderer abstraction (`rendering_gpu`, with WebGL2 as one backend). A citro3d (PICA200) backend would draw sprites as textured quads straight at 320×240. The PICA200 has no paletted textures, so use RGBA5551 or RGB565 textures, half the size of 32-bit. A cheaper fallback is software compositing straight into a 320×240 RGB565 buffer with dirty rectangles, since most Mulle frames change only a small area.
3. ~~**Shrink the binary.**~~ Mostly done; see "Binary size" above. Optional next cut: Shockwave 3D and physics behind a cargo feature (about 1.3 MB).
4. **Text.** Embed one small font and rasterize system-font fields with it (e.g. `fontdue`, pure Rust). The login name list and the diploma need it.
5. ~~**The 3DS front end.**~~ Runs in Azahar (Old 3DS mode); see "The 3DS build" above. Not yet checked: real hardware, sound (Azahar needs a `dspfirm.cdc` on its SD card), and swkbd name entry.
6. **Frame rate.** Hardware ran the garage, junk yard and road at 7.6–9 fps (see "Frame time on hardware"). Incremental redraw is done (not yet measured on hardware). Next: profile frame Lingo per handler (50–59 ms a frame on the road), tap handlers, and movie loading (5–24 s).
7. **Memory past the road.** Not yet measured: the destinations (`82`–`94`), saving cars (`06`), the diploma (`08`), and long sessions. The scene-change pause is now parsing the new movie and its score (the shared casts are cached). The parsed score and cast indexes of linked files are the largest remaining items.

Steps 1–3 can be developed and measured on the desktop with `native/`. The memory report and the headless scripts show progress against the 64 MB budget before any 3DS hardware is involved.
