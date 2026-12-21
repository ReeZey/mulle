//! Native front end for DirPlayer playing Mulle Meck.
//!
//! This is the desktop stand-in for a future Old 3DS build: the stage is
//! rendered in software at 640×480 and shown 2×2-averaged at 320×240 (the 3DS
//! bottom screen), input is "touch" (mouse at 2× coordinates), saves are files.
//!
//! Usage:
//!   mulle-native headless [--frames N] [--shots DIR] [--script FILE]
//!
//! `headless` boots the game without a window and reports frame times and
//! memory against Old 3DS budgets. A script file drives it (one command per
//! line): `step N`, `click X Y` (3DS bottom-screen coordinates),
//! `type TEXT`, `key NAME`, `shot NAME`, `eval LINGO`, `quit` (the game's
//! own quit, which saves).

mod resolve;
mod stage;
#[cfg(feature = "window")]
mod window;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use vm_rust::player::testing::TestPlayer;
use vm_rust::player::testing_shared::TestHarness;
use vm_rust::player::{reserve_player_mut, run_single_frame, fire_pending_timeouts};

/// Counts live heap bytes, to tell real retention from allocator slack.
/// With MULLE_HEAPPROF=1 it also remembers the call site of every live
/// allocation of 64 KiB or more (`heapsites` script command).
struct CountingAlloc;
static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PROF: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SITES: std::sync::Mutex<Option<std::collections::HashMap<usize, (usize, String)>>> =
    std::sync::Mutex::new(None);
static PEAK_SNAP: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PEAK_SITES: std::sync::Mutex<Option<(usize, std::collections::HashMap<usize, (usize, String)>)>> =
    std::sync::Mutex::new(None);
thread_local! { static IN_PROF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }

fn site_of_caller() -> String {
    let bt = std::backtrace::Backtrace::force_capture().to_string();
    // The first few source locations inside vm-rust (release builds inline
    // most functions, but keep line tables).
    let mut frames: Vec<String> = Vec::new();
    for line in bt.lines() {
        let l = line.trim();
        if let Some(loc) = l.strip_prefix("at ") {
            if let Some(i) = loc.find("vm-rust/src/") {
                let short = loc[i + "vm-rust/src/".len()..].to_string();
                let short = short.rsplitn(2, ':').nth(1).unwrap_or(&short).to_string(); // drop column
                if frames.last() != Some(&short) {
                    frames.push(short);
                }
                if frames.len() == 6 { break; }
            }
        }
    }
    frames.join(" < ")
}

fn prof_track(p: *mut u8, size: usize) {
    if size < 65536 || !PROF.load(std::sync::atomic::Ordering::Relaxed) || p.is_null() {
        return;
    }
    IN_PROF.with(|f| {
        if f.get() { return; }
        f.set(true);
        let site = site_of_caller();
        if let Ok(mut m) = SITES.lock() {
            let m = m.get_or_insert_with(Default::default);
            m.insert(p as usize, (size, site));
            // Keep a copy of the large allocations live at each new peak
            // (`peaksites`): a load's transient peak is gone by the time a
            // script line can ask.
            let live = LIVE.load(std::sync::atomic::Ordering::Relaxed);
            if live > PEAK_SNAP.load(std::sync::atomic::Ordering::Relaxed) + (1 << 20) {
                PEAK_SNAP.store(live, std::sync::atomic::Ordering::Relaxed);
                if let Ok(mut snap) = PEAK_SITES.lock() {
                    *snap = Some((live, m.clone()));
                }
            }
        }
        f.set(false);
    });
}

fn prof_untrack(p: *mut u8) {
    if !PROF.load(std::sync::atomic::Ordering::Relaxed) { return; }
    IN_PROF.with(|f| {
        if f.get() { return; }
        f.set(true);
        if let Ok(mut m) = SITES.lock() {
            if let Some(m) = m.as_mut() { m.remove(&(p as usize)); }
        }
        f.set(false);
    });
}

/// The large allocations live at the highest heap peak seen so far.
pub fn peak_sites_report() {
    let snap = PEAK_SITES.lock().ok().and_then(|s| s.clone());
    let Some((live, m)) = snap else { eprintln!("no peak snapshot (MULLE_HEAPPROF=1)"); return };
    let tracked: usize = m.values().map(|v| v.0).sum();
    eprintln!("at peak: live heap {:.1} MiB, of which {:.1} MiB in allocations of 64 KiB or more",
        live as f64 / 1048576.0, tracked as f64 / 1048576.0);
    print_sites(&m);
}

pub fn heap_sites_report() {
    let Ok(m) = SITES.lock() else { return };
    let Some(m) = m.as_ref() else { eprintln!("heap profiling is off (MULLE_HEAPPROF=1)"); return };
    print_sites(m);
}

fn print_sites(m: &std::collections::HashMap<usize, (usize, String)>) {
    let mut agg: std::collections::HashMap<&str, (usize, usize)> = Default::default();
    for (size, site) in m.values() {
        let e = agg.entry(site.as_str()).or_default();
        e.0 += 1; e.1 += size;
    }
    let mut v: Vec<_> = agg.into_iter().collect();
    v.sort_by_key(|x| std::cmp::Reverse(x.1.1));
    for (site, (n, bytes)) in v.into_iter().take(15) {
        eprintln!("  {:>7.1} MiB in {:>5} allocs  {}", bytes as f64 / 1048576.0, n, site);
    }
}

unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 {
        let now = LIVE.fetch_add(l.size(), std::sync::atomic::Ordering::Relaxed) + l.size();
        PEAK.fetch_max(now, std::sync::atomic::Ordering::Relaxed);
        let p = unsafe { std::alloc::System.alloc(l) };
        prof_track(p, l.size());
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) {
        LIVE.fetch_sub(l.size(), std::sync::atomic::Ordering::Relaxed);
        if l.size() >= 65536 { prof_untrack(p); }
        unsafe { std::alloc::System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: std::alloc::Layout, n: usize) -> *mut u8 {
        let now = LIVE.fetch_add(n, std::sync::atomic::Ordering::Relaxed) + n;
        PEAK.fetch_max(now, std::sync::atomic::Ordering::Relaxed);
        LIVE.fetch_sub(l.size(), std::sync::atomic::Ordering::Relaxed);
        if l.size() >= 65536 { prof_untrack(p); }
        let q = unsafe { std::alloc::System.realloc(p, l, n) };
        prof_track(q, n);
        q
    }
}
#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

pub fn live_heap_mib() -> usize {
    LIVE.load(std::sync::atomic::Ordering::Relaxed) / 1048576
}

pub fn peak_heap_mib() -> f64 {
    PEAK.load(std::sync::atomic::Ordering::Relaxed) as f64 / 1048576.0
}

struct Logger;
impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("[{}] {}", r.level(), r.args());
        }
    }
    fn flush(&self) {}
}
static LOGGER: Logger = Logger;

fn game_root() -> PathBuf {
    if let Ok(p) = std::env::var("MULLE_GAME") {
        return PathBuf::from(p);
    }
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().join("game")
}

/// Resident and peak memory in KiB (Linux), for the Old 3DS budget check.
pub fn mem_kib() -> (u64, u64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        status
            .lines()
            .find(|l| l.starts_with(name))
            .and_then(|l| l.split_whitespace().nth(1))
            .and_then(|v| v.parse().ok())
            .unwrap_or(0)
    };
    (field("VmRSS:"), field("VmHWM:"))
}

/// Load the Liberation faces (SIL Open Font License; metric-compatible with
/// Times New Roman and Arial) from `dir`.
pub fn install_ttf_fonts(dir: &Path) {
    use vm_rust::player::font::ttf_native::{install_ttf, TtfFamily};
    for (family, file) in [
        (TtfFamily::Serif, "LiberationSerif-Regular.ttf"),
        (TtfFamily::Sans, "LiberationSans-Regular.ttf"),
    ] {
        match std::fs::read(dir.join(file)) {
            Ok(bytes) => {
                install_ttf(family, bytes);
            }
            Err(e) => log::warn!("{file} not loaded: {e}"),
        }
    }
}

/// Quit the way the game's own quit key does (`systemKeys` in the `00` cast:
/// `stopMovie()`, `killall()`, `quit()`). `killall` kills `gMulleGlobals`,
/// whose `kill` saves the player (car, junk piles, missions) to the data cast.
/// Closing the window skips that otherwise, and the session is lost.
pub async fn quit_game(player: &TestPlayer) {
    for call in ["stopMovie()", "killall()"] {
        if let Err(e) = player.eval_datum(call).await {
            eprintln!("quit: {call} failed: {}", e.message);
        }
    }
}

pub async fn boot(root: &Path) -> TestPlayer {
    let files = resolve::GameFiles { root: root.to_path_buf() };
    vm_rust::platform::set_file_resolver(Box::new(move |p| files.resolve(p)));
    vm_rust::platform::set_storage_dir(root.join("Save"));

    let mut player = TestPlayer::new();
    // Text in system fonts (the game's fields are Times) from TrueType.
    // MULLE_TTF=0 keeps the old 5×7 fallback, for comparison.
    if std::env::var("MULLE_TTF").map_or(true, |v| v != "0") {
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        install_ttf_fonts(&assets);
    }
    let font = std::env::var("MULLE_FONT").map(PathBuf::from).unwrap_or_else(|_| {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/charmap-system.png")
    });
    let _ = vm_rust::player::commands::run_player_command(
        vm_rust::player::commands::PlayerVMCommand::SetSystemFontPath(font.to_string_lossy().to_string()),
    )
    .await;
    // `game/` is both the CD root and the install folder: the movie lives in
    // Movies/, but `the moviePath` must be game/ (see inventory/dirplayer-plan.md).
    let fake = url::Url::from_file_path(root.join("LBSTART.DXR")).unwrap().to_string();
    reserve_player_mut(|p| p.movie_path_override = Some(fake));
    // Decoded cast bitmaps are cached under a budget (the Old 3DS target).
    let cache_mb: usize = std::env::var("MULLE_BITMAP_CACHE_MB").ok().and_then(|v| v.parse().ok()).unwrap_or(16);
    reserve_player_mut(|p| p.bitmap_manager.set_cache_budget(cache_mb << 20));
    let movie = resolve::GameFiles { root: root.to_path_buf() }
        .resolve(&root.join("Movies").join("LBSTART.DXR"))
        .expect("game/Movies/LBSTART.DXR not found: set up game/ as in inventory/dirplayer-plan.md");
    player.load_movie(&movie.to_string_lossy()).await;
    player
}

/// One player tick: timeouts, then one score frame. Returns the time it took.
pub async fn tick() -> Duration {
    let t = Instant::now();
    run_tasks().await;
    fire_pending_timeouts().await;
    let (playing, _) = run_single_frame().await;
    if playing {
        // What the browser frame loop does after a frame: idle, sound tick
        // (fades, cue points), cuePassed, tempo refresh.
        vm_rust::player::run_frame_epilogue().await;
        vm_rust::player::refresh_tempo_after_frame();
    }
    run_tasks().await;
    t.elapsed()
}

/// Let tasks the player spawned (sound decoding, net loads, the event loop)
/// run. The executor polls them only while the main future is pending, and a
/// player frame usually completes without ever being pending.
pub async fn run_tasks() {
    for _ in 0..8 {
        vm_rust::rt::task::yield_now().await;
    }
}

pub fn tempo_ms() -> u64 {
    vm_rust::player::reserve_player_ref(|p| {
        let tempo = p.current_frame_tempo;
        if tempo > 0 { (1000 / tempo as u64).max(1) } else { 33 }
    })
}

static SLOW_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn slow_frame_ms() -> Option<u64> {
    let ms = SLOW_MS.load(std::sync::atomic::Ordering::Relaxed);
    if ms > 0 { return Some(ms); }
    std::env::var("MULLE_SLOW_MS").ok().and_then(|v| v.parse().ok())
}

async fn step(n: usize, stats: &mut Stats, out: &mut stage::Downscaled) {
    for _ in 0..n {
        let frame_start = Instant::now();
        vm_rust::player::native_audio::pump();
        stats.tick.push(tick().await);
        let t = Instant::now();
        out.render();
        // MULLE_SLOW_MS: stretch every frame to at least this long, to see
        // how the game's clock-driven parts behave at Old 3DS frame times.
        if let Some(ms) = slow_frame_ms() {
            while frame_start.elapsed() < Duration::from_millis(ms) {
                run_tasks().await;
                std::thread::sleep(Duration::from_millis(2));
            }
        }
        stats.render.push(t.elapsed());
        vm_rust::player::native_audio::pump();
        // Real time matters: sound timing and Lingo timers use clocks.
        let budget = Duration::from_millis(tempo_ms());
        while frame_start.elapsed() < budget {
            run_tasks().await;
            vm_rust::player::native_audio::pump();
            std::thread::sleep(Duration::from_millis(2));
        }
    }
}

struct Stats {
    tick: Vec<Duration>,
    render: Vec<Duration>,
}

impl Stats {
    fn report(&self) {
        let pct = |v: &Vec<Duration>, q: f64| {
            let mut s: Vec<_> = v.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
            s.sort_by(|a, b| a.partial_cmp(b).unwrap());
            if s.is_empty() { 0.0 } else { s[((s.len() - 1) as f64 * q) as usize] }
        };
        let (rss, hwm) = mem_kib();
        eprintln!("--- {} frames", self.tick.len());
        eprintln!(
            "player tick ms:  median {:.2}  p95 {:.2}  max {:.2}",
            pct(&self.tick, 0.5), pct(&self.tick, 0.95), pct(&self.tick, 1.0)
        );
        eprintln!(
            "render+scale ms: median {:.2}  p95 {:.2}  max {:.2}",
            pct(&self.render, 0.5), pct(&self.render, 0.95), pct(&self.render, 1.0)
        );
        eprintln!("memory: now {} MiB, peak {} MiB", rss / 1024, hwm / 1024);
    }
}

/// A sound device that plays nothing but consumes samples in real time, so a
/// headless run times sounds (and their cue points) as a real device would.
/// On with MULLE_CLOCK_AUDIO=1.
struct ClockSink {
    start: Instant,
    queued_total: u64,
}

impl vm_rust::player::native_audio::AudioSink for ClockSink {
    fn sample_rate(&self) -> u32 { 32728 }
    fn queued_frames(&self) -> usize {
        let played = (self.start.elapsed().as_secs_f64() * 32728.0) as u64;
        self.queued_total.saturating_sub(played) as usize
    }
    fn queue(&mut self, frames: &[i16]) {
        let played = (self.start.elapsed().as_secs_f64() * 32728.0) as u64;
        // An underrun restarts from now, as a device would.
        self.queued_total = self.queued_total.max(played) + (frames.len() / 2) as u64;
    }
}

async fn headless(args: &[String]) {
    if std::env::var_os("MULLE_CLOCK_AUDIO").is_some() {
        vm_rust::player::native_audio::set_lead_time(0.1);
        vm_rust::player::native_audio::set_sink(Box::new(ClockSink { start: Instant::now(), queued_total: 0 }));
    }
    let mut frames = 300usize;
    let mut shots = PathBuf::from("shots");
    let mut script: Option<String> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--frames" => { frames = args[i + 1].parse().unwrap(); i += 1; }
            "--shots" => { shots = PathBuf::from(&args[i + 1]); i += 1; }
            "--script" => { script = Some(std::fs::read_to_string(&args[i + 1]).unwrap()); i += 1; }
            other => panic!("unknown option {other}"),
        }
        i += 1;
    }
    std::fs::create_dir_all(&shots).unwrap();
    let root = game_root();
    let t = Instant::now();
    let mut player = boot(&root).await;
    let (rss, _) = mem_kib();
    eprintln!("boot: {:.0} ms, memory {} MiB", t.elapsed().as_secs_f64() * 1000.0, rss / 1024);

    let mut stats = Stats { tick: vec![], render: vec![] };
    let mut out = stage::Downscaled::new();

    let script = script.unwrap_or_else(|| format!("step {frames}\nshot end"));
    for line in script.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
        let (cmd, rest) = line.split_once(' ').unwrap_or((line, ""));
        match cmd {
            "step" => step(rest.parse().unwrap(), &mut stats, &mut out).await,
            "click" => {
                let mut it = rest.split_whitespace().map(|v| v.parse::<i32>().unwrap());
                let (x, y) = (it.next().unwrap() * 2, it.next().unwrap() * 2);
                player.mouse_move(x, y).await;
                player.mouse_down(x, y).await;
                step(1, &mut stats, &mut out).await;
                player.mouse_up(x, y).await;
            }
            "move" => {
                // `move X Y` (screen pixels; negative values leave the stage).
                let mut it = rest.split_whitespace().map(|v| v.parse::<i32>().unwrap());
                let (x, y) = (it.next().unwrap() * 2, it.next().unwrap() * 2);
                player.mouse_move(x, y).await;
            }
            "down" | "up" => {
                // `down X Y` / `up X Y`: a lone press or release, to replay a
                // stylus drag (press, `move`s, release) as the 3DS sends it.
                let mut it = rest.split_whitespace().map(|v| v.parse::<i32>().unwrap());
                let (x, y) = (it.next().unwrap() * 2, it.next().unwrap() * 2);
                if cmd == "down" { player.mouse_down(x, y).await } else { player.mouse_up(x, y).await }
            }
            "slow" => {
                // `slow N`: from here on, every frame takes at least N ms.
                SLOW_MS.store(rest.trim().parse().unwrap(), std::sync::atomic::Ordering::Relaxed);
            }
            "dblclick" => {
                // As the 3DS front end delivers a double tap: the second press
                // follows the first release with no frame between, so the two
                // presses are one frame apart however long frames take.
                let mut it = rest.split_whitespace().map(|v| v.parse::<i32>().unwrap());
                let (x, y) = (it.next().unwrap() * 2, it.next().unwrap() * 2);
                player.mouse_move(x, y).await;
                player.mouse_down(x, y).await;
                step(1, &mut stats, &mut out).await;
                player.mouse_up(x, y).await;
                player.mouse_down(x, y).await;
                step(1, &mut stats, &mut out).await;
                player.mouse_up(x, y).await;
            }
            "type" => {
                for ch in rest.chars() {
                    let code = ch.to_uppercase().next().unwrap_or(ch) as u32 as u16;
                    player.key_down(&ch.to_string(), code).await;
                    step(1, &mut stats, &mut out).await;
                    player.key_up(&ch.to_string(), code).await;
                }
            }
            "key" => {
                let (name, code) = match rest {
                    "enter" => ("Enter", 13u16),
                    "backspace" => ("Backspace", 8),
                    "left" => ("ArrowLeft", 37), "up" => ("ArrowUp", 38),
                    "right" => ("ArrowRight", 39), "down" => ("ArrowDown", 40),
                    other => panic!("unknown key {other}"),
                };
                player.key_down(name, code).await;
                step(1, &mut stats, &mut out).await;
                player.key_up(name, code).await;
            }
            // rprof N: render the current frame N times and print the
            // slowest sprites (time per draw).
            "rprof" => {
                let n: u32 = rest.parse().unwrap_or(20);
                vm_rust::rendering::render_profile::enable();
                let t = std::time::Instant::now();
                vm_rust::player::reserve_player_mut(|p| {
                    let (w, h) = (p.movie.rect.width() as u16, p.movie.rect.height() as u16);
                    let mut bmp = vm_rust::player::bitmap::bitmap::Bitmap::new(
                        w, h, 32, 32, 0,
                        vm_rust::player::bitmap::bitmap::PaletteRef::BuiltIn(vm_rust::player::bitmap::bitmap::get_system_default_palette()),
                    );
                    for _ in 0..n {
                        vm_rust::rendering::render_stage_to_bitmap(p, &mut bmp, None);
                    }
                });
                let total = t.elapsed().as_secs_f64() * 1000.0 / n as f64;
                let rows = vm_rust::rendering::render_profile::take();
                let sprites: f64 = rows.iter().map(|r| r.1 .0 as f64).sum::<f64>() / 1e6 / n as f64;
                eprintln!("rprof stage {total:.2} ms/frame, sprites {sprites:.2}, other {:.2}", total - sprites);
                for ((ch, lib, m, kind), (ns, draws)) in rows.iter().take(15) {
                    let name = vm_rust::player::reserve_player_ref(|p| {
                        p.movie.cast_manager.find_member_by_ref(&vm_rust::player::cast_lib::CastMemberRef { cast_lib: *lib, cast_member: *m })
                            .map(|mm| mm.name.clone()).unwrap_or_default()
                    });
                    eprintln!("rprof  ch{ch:3} {lib}:{m:<4} {kind:<10} {:7.3} ms  {name}", *ns as f64 / 1e6 / *draws as f64);
                }
            }
            // lprof N: run N frames with the Lingo sampling profiler on and
            // print where the time went.
            "lprof" => {
                let n: usize = rest.parse().unwrap_or(100);
                vm_rust::player::profiling::exact_start();
                let k = stats.tick.len();
                step(n, &mut stats, &mut out).await;
                let ticks: f64 = stats.tick[k..].iter().map(|d| d.as_secs_f64() * 1000.0).sum();
                let renders: f64 = stats.render[k..].iter().map(|d| d.as_secs_f64() * 1000.0).sum();
                eprintln!("lprof {n} frames: tick {:.3} ms/frame, render {:.3} ms/frame", ticks / n as f64, renders / n as f64);
                for line in vm_rust::player::profiling::exact_report(30).lines() {
                    eprintln!("lprof {line}");
                }
            }
            "shot" => {
                let p = shots.join(format!("{rest}.png"));
                out.save_png(&p);
                eprintln!("shot {}", p.display());
            }
            "state" => vm_rust::player::reserve_player_ref(|p| {
                eprintln!(
                    "state movie={} frame={} playing={} paused={} pend={} depth={} trans={} hold={} until={:?} scopes={}",
                    p.movie.file_name, p.movie.current_frame, p.is_playing, p.is_script_paused, p.pending_movie_init,
                    p.handler_stack_depth, p.is_in_transition, p.score_transition_active,
                    p.transition_hold_until_ms, p.scope_count
                );
            }),
            "quit" => quit_game(&player).await,
            "eval" => match player.eval_datum(rest).await {
                Ok(v) => eprintln!("eval {rest} = {v:?}"),
                Err(e) => eprintln!("eval {rest} failed: {}", e.message),
            },
            "sound" => vm_rust::player::reserve_player_ref(|p| {
                for i in 0..p.sound_manager.num_channels() {
                    let ch = p.sound_manager.get_channel(i).unwrap();
                    let ch = ch.borrow();
                    if ch.status != vm_rust::player::handlers::datum_handlers::sound_channel::SoundStatus::Idle {
                        eprintln!(
                            "sound ch{}: {:?} start={:.2} now={:.2} src={} dur={:?}",
                            i + 1, ch.status, ch.playback_start_context_time, ch.context_time(),
                            ch.source_node.is_some(),
                            ch.source_node.as_ref().and_then(|s| s.buffer()).map(|b| b.duration())
                        );
                        eprintln!(
                            "   cues {:?} next={} pending={}",
                            ch.sound_member.as_ref().map(|m| (m.cue_point_times.clone(), m.cue_point_names.clone())),
                            ch.next_cue_index, p.pending_cue_events.len()
                        );
                    }
                }
            }),
            "heapsites" => heap_sites_report(),
            "peaksites" => peak_sites_report(),
            "memreport" => {
                let r = vm_rust::player::reserve_player_ref(|p| vm_rust::player::mem_report::memory_report(p));
                eprint!("{r}");
            }
            "mem" => { let (r, h) = mem_kib(); eprintln!("memory: now {} MiB, peak {} MiB, live heap {} MiB (peak {:.1} MiB)", r / 1024, h / 1024, live_heap_mib(), peak_heap_mib()); }
            other => panic!("unknown script command {other}"),
        }
    }
    stats.report();
    let mut c = out.composite_ms.clone();
    c.sort_by(|a, b| a.partial_cmp(b).unwrap());
    if !c.is_empty() {
        eprintln!("  of which stage compositing ms: median {:.2}  p95 {:.2}", c[c.len() / 2], c[(c.len() - 1) * 95 / 100]);
    }
    let [full, part, none] = out.damage_counts;
    if full + part + none > 0 {
        eprintln!(
            "  redraws: {full} full, {part} partial (mean {:.1}% of the stage), {none} unchanged",
            if part > 0 { out.damage_area as f64 / part as f64 / (640.0 * 480.0) * 100.0 } else { 0.0 }
        );
    }
    if out.check_frames > 0 {
        eprintln!("  damage check: {} of {} frames differ from a full redraw", out.check_failures, out.check_frames);
    }
}

fn main() {
    if std::env::var("MULLE_HEAPPROF").is_ok_and(|v| v == "1") {
        PROF.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    let _ = log::set_logger(&LOGGER).map(|()| log::set_max_level(log::LevelFilter::Warn));
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("headless") => vm_rust::rt::task::block_on(headless(&args[1..])),
        #[cfg(feature = "window")]
        None | Some("play") => {
            let scale = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
            vm_rust::rt::task::block_on(window::run(scale))
        }
        _ => {
            eprintln!("usage: mulle-native [play [SCALE]] | headless [--frames N] [--shots DIR] [--script FILE]");
            std::process::exit(2);
        }
    }
}
