//! Nintendo 3DS front end for DirPlayer playing Mulle Meck, aimed at the
//! Old 3DS (64 MB for the application, ARM11 at 268 MHz).
//!
//! The game runs on the bottom (touch) screen: the 640×480 stage is drawn in
//! software and box-averaged to 320×240, and a tap at screen pixel (x, y) is
//! a click at stage (2x, 2y). The top screen shows status and timings.
//!
//! Controls: touch = mouse (double tap = double click), D-pad = arrow keys,
//! A = Enter, B = Backspace,
//! X = system keyboard (the text is typed into the game), R = toggle a 1:1
//! view of the stage around the last tap (circle pad pans), START = quit.
//!
//! Files on the SD card (the player's own copy of the game):
//!   /3ds/mulle/game/                the game folder, laid out as `game/` in
//!                                   inventory/dirplayer-plan.md
//!   /3ds/mulle/charmap-system.png   DirPlayer's system font
//!   /3ds/mulle/LiberationSerif-Regular.ttf, LiberationSans-Regular.ttf
//!                                   text in system fonts (native/assets/)
//! Saves go to /3ds/mulle/game/Save/.
#![feature(allocator_api)]

#[path = "../../native/src/resolve.rs"]
mod resolve;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ctru::applets::swkbd::{Button, SoftwareKeyboard};
use ctru::linear::LinearAllocator;
use ctru::prelude::*;
use ctru::services::gfx::{Flush, Screen, Swap};
use ctru::services::ndsp::wave::{Status, Wave};
use ctru::services::ndsp::{AudioFormat, AudioMix, Channel, InterpolationType, Ndsp, OutputMode};
use vm_rust::player::bitmap::bitmap::{get_system_default_palette, Bitmap, PaletteRef};
use vm_rust::player::native_audio::AudioSink;
use vm_rust::player::testing::TestPlayer;
use vm_rust::player::testing_shared::TestHarness;
use vm_rust::player::{fire_pending_timeouts, reserve_player_mut, run_single_frame};
use vm_rust::rt::task::block_on;

const ROOT: &str = "/3ds/mulle";

// ---- Memory split ----
//
// libctru splits the application's free memory between its normal heap (where
// Rust allocates) and a "linear" heap for buffers the GPU and DSP read. Left
// at 0 it gives the linear heap half, and caps the normal heap at 24 MB. This
// app needs about 1 MB of linear memory (two screens' framebuffers and the
// sound buffers), so keep 6 MB and give everything else to the heap.
// libctru writes the final sizes back, so these must be mutable.
#[unsafe(no_mangle)]
static mut __ctru_linear_heap_size: u32 = 6 << 20;
#[unsafe(no_mangle)]
static mut __ctru_heap_size: u32 = 0;

fn heap_split() -> (u32, u32) {
    unsafe {
        (
            std::ptr::read_volatile(&raw const __ctru_heap_size),
            std::ptr::read_volatile(&raw const __ctru_linear_heap_size),
        )
    }
}

// ---- Live heap counter (the 64 MB budget is the thing to watch) ----

struct CountingAlloc;
static LIVE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static PEAK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

unsafe impl std::alloc::GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 {
        let p = unsafe { std::alloc::System.alloc(l) };
        if p.is_null() {
            log_oom(l.size());
        } else {
            let now = LIVE.fetch_add(l.size(), std::sync::atomic::Ordering::Relaxed) + l.size();
            PEAK.fetch_max(now, std::sync::atomic::Ordering::Relaxed);
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) {
        LIVE.fetch_sub(l.size(), std::sync::atomic::Ordering::Relaxed);
        unsafe { std::alloc::System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: std::alloc::Layout, n: usize) -> *mut u8 {
        let q = unsafe { std::alloc::System.realloc(p, l, n) };
        if q.is_null() {
            log_oom(n);
        } else {
            LIVE.fetch_sub(l.size(), std::sync::atomic::Ordering::Relaxed);
            let now = LIVE.fetch_add(n, std::sync::atomic::Ordering::Relaxed) + n;
            PEAK.fetch_max(now, std::sync::atomic::Ordering::Relaxed);
        }
        q
    }
}

#[global_allocator]
static ALLOC: CountingAlloc = CountingAlloc;

/// A failed allocation aborts the app without a panic (so the panic hook never
/// runs): record it first. Formats into the log's existing buffer, so it
/// allocates nothing. A large request failing with the live heap well under
/// the budget means fragmentation rather than a full heap.
fn log_oom(size: usize) {
    use std::io::Write;
    if let Ok(mut f) = LOG_FILE.try_lock() {
        if let Some(f) = f.as_mut() {
            let live = LIVE.load(std::sync::atomic::Ordering::Relaxed);
            let peak = PEAK.load(std::sync::atomic::Ordering::Relaxed);
            let _ = writeln!(
                f,
                "[OOM] allocating {size} bytes failed (live heap {:.1} MiB, peak {:.1} MiB)",
                mib(live),
                mib(peak)
            );
            let _ = f.flush();
        }
    }
}

fn mib(b: usize) -> f64 {
    b as f64 / 1048576.0
}

// ---- Logging: warnings and errors to the top-screen console ----

/// Warnings and up go to sdmc:/3ds/mulle/log.txt (readable from a PC or
/// from an emulator's SD folder); errors also go to the top screen.
struct Logger;
/// Buffered: each unbuffered line was its own SD write, and a burst of
/// warnings (thousands while a movie loads) stalled the game for tens of
/// seconds. Flushed on errors, on every status line, and on exit.
static LOG_FILE: std::sync::Mutex<Option<std::io::BufWriter<std::fs::File>>> = std::sync::Mutex::new(None);
impl log::Log for Logger {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }
    fn log(&self, r: &log::Record) {
        if !self.enabled(r.metadata()) {
            return;
        }
        if r.level() <= log::Level::Error {
            println!("[{}] {}", r.level(), r.args());
        }
        log_line(&format!("[{}] {}", r.level(), r.args()));
        if r.level() <= log::Level::Error {
            flush_log();
        }
    }
    fn flush(&self) {
        flush_log();
    }
}

fn log_line(s: &str) {
    use std::io::Write;
    if let Ok(mut f) = LOG_FILE.lock() {
        if let Some(f) = f.as_mut() {
            let _ = writeln!(f, "{s}");
        }
    }
}
fn flush_log() {
    use std::io::Write;
    if let Ok(mut f) = LOG_FILE.lock() {
        if let Some(f) = f.as_mut() {
            let _ = f.flush();
        }
    }
}
static LOGGER: Logger = Logger;

// ---- Sound: DirPlayer's mixer → NDSP ----

/// Frames per NDSP buffer (~31 ms at 32728 Hz) and how many rotate.
const WAVE_FRAMES: usize = 1024;
/// 12 × 1024 frames ≈ 375 ms, room for the mixer's 250 ms lead: an Old 3DS
/// frame often takes over 100 ms, and sound is only mixed between steps of
/// it, so a shorter lead ran dry and the sound stuttered.
const WAVES: usize = 12;

type WaveBuf = Box<[u8], LinearAllocator>;

/// Feeds the software mixer's output to one NDSP channel through a ring of
/// wave buffers in LINEAR memory.
struct NdspSink {
    channel: Channel<'static>,
    // Boxed slice, never resized: NDSP holds pointers into queued waves.
    waves: Box<[Wave<WaveBuf>]>,
    next: usize,
    staged: Vec<i16>,
}

impl NdspSink {
    fn new() -> Option<NdspSink> {
        let ndsp: &'static mut Ndsp = Box::leak(Box::new(Ndsp::new().ok()?));
        ndsp.set_output_mode(OutputMode::Stereo);
        let mut channel = ndsp.channel(0).ok()?;
        channel.set_interpolation(InterpolationType::Linear);
        channel.set_sample_rate(Self::RATE as f32);
        channel.set_format(AudioFormat::PCM16Stereo);
        channel.set_mix(&AudioMix::default());
        let waves = (0..WAVES)
            .map(|_| {
                let buf: WaveBuf = Box::new_in([0u8; WAVE_FRAMES * 4], LinearAllocator);
                Wave::new(buf, AudioFormat::PCM16Stereo, false)
            })
            .collect::<Vec<_>>()
            .into_boxed_slice();
        Some(NdspSink { channel, waves, next: 0, staged: Vec::new() })
    }

    /// NDSP's native output rate; mixing at it avoids a resample.
    const RATE: u32 = 32728;

    fn busy(w: &Wave<WaveBuf>) -> bool {
        matches!(w.status(), Status::Queued | Status::Playing)
    }
}

impl AudioSink for NdspSink {
    fn sample_rate(&self) -> u32 {
        Self::RATE
    }
    fn queued_frames(&self) -> usize {
        self.staged.len() / 2 + self.waves.iter().filter(|w| Self::busy(w)).count() * WAVE_FRAMES
    }
    fn queue(&mut self, frames: &[i16]) {
        self.staged.extend_from_slice(frames);
        while self.staged.len() >= WAVE_FRAMES * 2 {
            let wave = &mut self.waves[self.next];
            if Self::busy(wave) {
                break;
            }
            if let Ok(buf) = wave.get_buffer_mut() {
                for (i, s) in self.staged[..WAVE_FRAMES * 2].iter().enumerate() {
                    buf[i * 2..i * 2 + 2].copy_from_slice(&s.to_le_bytes());
                }
            }
            let _ = self.channel.queue_wave(wave);
            self.staged.drain(..WAVE_FRAMES * 2);
            self.next = (self.next + 1) % WAVES;
        }
    }
}

// ---- Player driving (same sequence as the desktop front end) ----

async fn boot(root: &Path) -> TestPlayer {
    let files = resolve::GameFiles { root: root.to_path_buf() };
    vm_rust::platform::set_file_resolver(Box::new(move |p| files.resolve(p)));
    vm_rust::platform::set_storage_dir(root.join("Save"));

    let mut player = TestPlayer::new();
    // Text in system fonts (the game's fields are Times 24) from TrueType.
    for (family, file) in [
        (vm_rust::player::font::ttf_native::TtfFamily::Serif, "LiberationSerif-Regular.ttf"),
        (vm_rust::player::font::ttf_native::TtfFamily::Sans, "LiberationSans-Regular.ttf"),
    ] {
        match std::fs::read(Path::new(ROOT).join(file)) {
            Ok(bytes) => {
                vm_rust::player::font::ttf_native::install_ttf(family, bytes);
            }
            Err(e) => log::warn!("{file} not loaded ({e}); text in system fonts stays tiny"),
        }
    }
    let font = Path::new(ROOT).join("charmap-system.png");
    let _ = vm_rust::player::commands::run_player_command(
        vm_rust::player::commands::PlayerVMCommand::SetSystemFontPath(font.to_string_lossy().to_string()),
    )
    .await;
    // `game/` is both the CD root and the install folder (see dirplayer-plan.md).
    let fake = url::Url::from_file_path(root.join("LBSTART.DXR")).unwrap().to_string();
    reserve_player_mut(|p| p.movie_path_override = Some(fake));
    reserve_player_mut(|p| p.bitmap_manager.set_cache_budget(8 << 20));
    let movie = resolve::GameFiles { root: root.to_path_buf() }
        .resolve(&root.join("Movies").join("LBSTART.DXR"))
        .expect("Movies/LBSTART.DXR not found");
    player.load_movie(&movie.to_string_lossy()).await;
    player
}

async fn run_tasks() {
    for _ in 0..8 {
        vm_rust::rt::task::yield_now().await;
    }
}

async fn tick() {
    let t = Instant::now();
    run_tasks().await;
    fire_pending_timeouts().await;
    prof::add(prof::TASKS, t);
    let t = Instant::now();
    let (playing, _) = run_single_frame().await;
    prof::add(prof::FRAME, t);
    if playing {
        let t = Instant::now();
        vm_rust::player::run_frame_epilogue().await;
        vm_rust::player::refresh_tempo_after_frame();
        prof::add(prof::EPILOGUE, t);
    }
    let t = Instant::now();
    run_tasks().await;
    prof::add(prof::TASKS, t);
}

/// Mix sound now, counted as audio time.
fn pump_audio() {
    let t = Instant::now();
    vm_rust::player::native_audio::pump();
    prof::add(prof::AUDIO, t);
}

// ---- Frame time breakdown ----

/// Where each frame's time goes, summed over a report period (5 s) and kept
/// for the slowest frame of the period. Written to the log, shortened on the
/// top screen.
mod prof {
    use std::cell::RefCell;
    use std::time::Instant;

    pub const INPUT: usize = 0; // taps and keys: their Lingo handlers
    pub const TASKS: usize = 1; // async tasks (sound decoding, loads) and timeouts
    pub const FRAME: usize = 2; // run_single_frame: score and frame Lingo
    pub const EPILOGUE: usize = 3; // idle event, sound channels, cue points, cache trim
    pub const AUDIO: usize = 4; // mixing into NDSP buffers
    pub const STAGE: usize = 5; // compositing the 640x480 stage
    pub const BLIT: usize = 6; // stage -> bottom framebuffer
    pub const SWAP: usize = 7; // flush and swap buffers
    pub const WAIT: usize = 8; // idle until the tempo's next frame
    const N: usize = 9;
    const NAMES: [&str; N] = ["input", "tasks", "frame", "idle", "audio", "stage", "blit", "swap", "wait"];

    struct State {
        cur: [u64; N],
        sum: [u64; N],
        total: u64,
        frames: u32,
        worst: u64,
        worst_parts: [u64; N],
    }
    thread_local! {
        static S: RefCell<State> = const { RefCell::new(State {
            cur: [0; N], sum: [0; N], total: 0, frames: 0, worst: 0, worst_parts: [0; N],
        }) };
    }

    pub fn add(phase: usize, since: Instant) {
        let us = since.elapsed().as_micros() as u64;
        S.with(|s| s.borrow_mut().cur[phase] += us);
    }

    /// Close a frame that took `wall` (start of input to end of wait).
    pub fn end_frame(wall: Instant) {
        let us = wall.elapsed().as_micros() as u64;
        S.with(|s| {
            let mut s = s.borrow_mut();
            let cur = std::mem::take(&mut s.cur);
            for i in 0..N {
                s.sum[i] += cur[i];
            }
            s.total += us;
            s.frames += 1;
            // Busy time, not counting the wait, picks the slowest frame.
            let busy = us - cur[WAIT].min(us);
            if busy > s.worst {
                s.worst = busy;
                s.worst_parts = cur;
            }
        });
    }

    fn parts(p: &[u64; N], div: f64, out: &mut String) {
        use std::fmt::Write;
        let mut idx: Vec<usize> = (0..N).collect();
        idx.sort_by_key(|&i| std::cmp::Reverse(p[i]));
        for i in idx {
            let ms = p[i] as f64 / 1000.0 / div;
            if ms >= 0.5 {
                let _ = write!(out, " {} {:.0}", NAMES[i], ms);
            }
        }
    }

    /// The period's report, then a reset. `None` before any frame.
    /// Returns (log line, short screen line).
    pub fn report(target_ms: u64) -> Option<(String, String)> {
        S.with(|s| {
            let mut s = s.borrow_mut();
            if s.frames == 0 {
                return None;
            }
            let n = s.frames as f64;
            let fps = n * 1_000_000.0 / s.total as f64;
            let avg = s.total as f64 / 1000.0 / n;
            let accounted: u64 = s.sum.iter().sum();
            let other = s.total.saturating_sub(accounted) as f64 / 1000.0 / n;
            let mut line = format!(
                "{fps:.1}fps (tempo {:.0}) {avg:.0}ms/frame:",
                1000.0 / target_ms as f64
            );
            parts(&s.sum, n, &mut line);
            if other >= 0.5 {
                line += &format!(" other {other:.0}");
            }
            let mut short = line.clone();
            line += &format!(" | worst {:.0}ms:", s.worst as f64 / 1000.0);
            parts(&s.worst_parts, 1.0, &mut line);
            short.truncate(short.char_indices().nth(79).map_or(short.len(), |(i, _)| i));
            *s = State { cur: s.cur, sum: [0; N], total: 0, frames: 0, worst: 0, worst_parts: [0; N] };
            Some((line, short))
        })
    }
}

/// Where the pointer rests while the stylus is up: off the stage, as if a
/// mouse had left the window.
const PARK: (i32, i32) = (-1000, -1000);

/// On the road (movie `05`) the car steers toward the pointer, so it stays
/// where the stylus left it.
fn steers_by_pointer() -> bool {
    vm_rust::player::reserve_player_ref(|p| p.movie.file_name.to_ascii_uppercase().starts_with("05."))
}

fn tempo_ms() -> u64 {
    vm_rust::player::reserve_player_ref(|p| {
        let tempo = p.current_frame_tempo;
        if tempo > 0 { (1000 / tempo as u64).max(1) } else { 33 }
    })
}

enum Input {
    /// `quick`: within 500 ms of the previous press (a double tap).
    MouseDown(i32, i32, bool),
    MouseMove(i32, i32),
    /// A move that gets a frame of its own before the press that follows,
    /// so the game sees the pointer arrive with the button still up (see
    /// where it is queued).
    Hover(i32, i32),
    MouseUp(i32, i32),
    /// A key pressed and released from the system keyboard. Unlike a pad
    /// press it doesn't end the batch, so typed text arrives in one frame.
    Typed(String, u16),
    KeyDown(String, u16),
    KeyUp(String, u16),
}

async fn apply(player: &mut TestPlayer, ev: Input) {
    match ev {
        Input::MouseDown(x, y, _) => {
            player.mouse_move(x, y).await;
            player.mouse_down(x, y).await;
        }
        Input::MouseMove(x, y) | Input::Hover(x, y) => player.mouse_move(x, y).await,
        Input::MouseUp(x, y) => player.mouse_up(x, y).await,
        Input::Typed(k, c) => {
            player.key_down(&k, c).await;
            player.key_up(&k, c).await;
        }
        Input::KeyDown(k, c) => player.key_down(&k, c).await,
        Input::KeyUp(k, c) => player.key_up(&k, c).await,
    }
}

/// Replace a field's text `old` with `new` through key presses, as typing
/// would (the game's keyDown handlers see each key): caret to the end, delete
/// `old`, type `new`.
fn type_text(pending: &mut VecDeque<Input>, old: &str, new: &str) {
    let n = old.chars().count();
    for _ in 0..n {
        pending.push_back(Input::Typed("ArrowRight".into(), 39));
    }
    for _ in 0..n {
        pending.push_back(Input::Typed("Backspace".into(), 8));
    }
    for ch in new.chars() {
        let code = ch.to_uppercase().next().unwrap_or(ch) as u32 as u16;
        pending.push_back(Input::Typed(ch.to_string(), code));
    }
}

/// Open the system keyboard on `text` and, on OK, put what was typed into the
/// focused field in its place.
fn edit_with_keyboard(keyboard: &mut SoftwareKeyboard, apt: &Apt, gfx: &Gfx, pending: &mut VecDeque<Input>, text: &str) {
    // ctru-rs sizes the initial-text buffer by the string's byte length and
    // ends it with a NUL inside that length: an empty string panics, and the
    // last character is lost. Pass None for empty text and pad by one byte.
    let shown = text.trim_end();
    keyboard.set_initial_text((!shown.is_empty()).then(|| std::borrow::Cow::Owned(format!("{shown} "))));
    if let Ok((new, Button::Right)) = keyboard.launch(apt, gfx) {
        type_text(pending, text, &new);
    }
}

fn pad_key(keys: KeyPad) -> Vec<(&'static str, u16)> {
    let mut v = Vec::new();
    for (k, name, code) in [
        (KeyPad::DPAD_LEFT, "ArrowLeft", 37),
        (KeyPad::DPAD_UP, "ArrowUp", 38),
        (KeyPad::DPAD_RIGHT, "ArrowRight", 39),
        (KeyPad::DPAD_DOWN, "ArrowDown", 40),
        (KeyPad::A, "Enter", 13),
        (KeyPad::B, "Backspace", 8),
    ] {
        if keys.contains(k) {
            v.push((name, code));
        }
    }
    v
}

// ---- Stage → bottom screen ----

/// What the bottom screen shows of the 640×480 stage.
#[derive(Clone, Copy)]
struct View {
    /// false: whole stage averaged 2×2 to 320×240. true: a 320×240 window
    /// of it at 1:1 (readable text), starting at `ox`, `oy`.
    zoom: bool,
    ox: i32,
    oy: i32,
}

impl View {
    /// Stage coordinates of bottom-screen pixel (x, y).
    fn to_stage(&self, x: i32, y: i32) -> (i32, i32) {
        if self.zoom { (self.ox + x, self.oy + y) } else { (x * 2, y * 2) }
    }
    fn clamp(&mut self, sw: i32, sh: i32) {
        self.ox = self.ox.clamp(0, (sw - 320).max(0));
        self.oy = self.oy.clamp(0, (sh - 240).max(0));
    }
}

/// What changed on screen, in screen pixels.
#[derive(Clone)]
enum ScreenDamage {
    Full,
    /// (x0, y0, x1, y1), exclusive ends; empty when nothing changed.
    Rects(Vec<(usize, usize, usize, usize)>),
}

/// The stage bitmap, what the incremental renderer knows about it, and the
/// screen damage of the previous frame. The bottom screen is double
/// buffered, so the buffer being drawn holds the frame before last: it needs
/// this frame's damage and the last one's.
struct BottomView {
    stage: Option<Bitmap>,
    damage: vm_rust::rendering_damage::StageDamage,
    last: ScreenDamage,
    last_view: Option<(bool, i32, i32)>,
    last_draw: Option<Instant>,
}

impl BottomView {
    fn new() -> BottomView {
        BottomView { stage: None, damage: vm_rust::rendering_damage::StageDamage::new(), last: ScreenDamage::Full, last_view: None, last_draw: None }
    }
}

/// Render the stage and write the view of it into the bottom screen's
/// framebuffer (BGR8, stored rotated: 320 columns of 240 pixels, bottom-up).
/// Only what changed is redrawn and copied.
fn draw(screen: &mut BottomView, fb: *mut u8, view: &mut View) {
    use vm_rust::rendering_damage::Damage;
    let t = Instant::now();
    let damage = reserve_player_mut(|player| {
        let w = player.movie.rect.width() as u16;
        let h = player.movie.rect.height() as u16;
        let bmp = match &mut screen.stage {
            Some(b) if b.width == w && b.height == h => b,
            slot => slot.insert(Bitmap::new(w, h, 32, 32, 0, PaletteRef::BuiltIn(get_system_default_palette()))),
        };
        screen.damage.render(player, bmp)
    });
    prof::add(prof::STAGE, t);
    // Mix sound between rendering and the copy: a slow frame otherwise
    // outlasts the queued audio.
    pump_audio();
    let t = Instant::now();
    let bmp = screen.stage.as_ref().unwrap();
    view.clamp(bmp.width as i32, bmp.height as i32);
    let view_key = (view.zoom, view.ox, view.oy);
    // A long gap between frames means something else may have drawn on the
    // bottom screen (the system keyboard, the HOME menu): copy it all.
    let gap = screen.last_draw.map_or(true, |d| d.elapsed() > Duration::from_millis(500));
    screen.last_draw = Some(Instant::now());
    let now = if gap || screen.last_view != Some(view_key) {
        ScreenDamage::Full
    } else {
        match damage {
            Damage::Full => ScreenDamage::Full,
            Damage::None => ScreenDamage::Rects(Vec::new()),
            Damage::Rects(r) => match to_screen(&r, bmp, view) {
                Some(r) => ScreenDamage::Rects(r),
                None => ScreenDamage::Full,
            },
        }
    };
    screen.last_view = Some(view_key);
    let todo = match (&now, &screen.last) {
        (ScreenDamage::Rects(a), ScreenDamage::Rects(b)) => ScreenDamage::Rects(a.iter().chain(b).cloned().collect()),
        _ => ScreenDamage::Full,
    };
    match todo {
        ScreenDamage::Full => blit(bmp, fb, view, 0, 0, 320, 240),
        ScreenDamage::Rects(rects) => {
            for (x0, y0, x1, y1) in rects {
                blit(bmp, fb, view, x0, y0, x1, y1);
            }
        }
    }
    screen.last = now;
    prof::add(prof::BLIT, t);
}

/// Stage rects → the screen pixels they touch, or `None` to copy everything.
fn to_screen(rects: &[vm_rust::player::geometry::IntRect], bmp: &Bitmap, view: &View) -> Option<Vec<(usize, usize, usize, usize)>> {
    let (sw, sh) = (bmp.width as i32, bmp.height as i32);
    let mut out = Vec::new();
    for r in rects {
        let (x0, y0, x1, y1) = if !view.zoom && sw == 640 && sh == 480 {
            (r.left / 2, r.top / 2, (r.right + 1) / 2, (r.bottom + 1) / 2)
        } else if view.zoom || (sw <= 320 && sh <= 240) {
            let (ox, oy) = if view.zoom { (view.ox, view.oy) } else { (0, 0) };
            (r.left - ox, r.top - oy, r.right - ox, r.bottom - oy)
        } else {
            return None;
        };
        let (x0, y0) = (x0.clamp(0, 320) as usize, y0.clamp(0, 240) as usize);
        let (x1, y1) = (x1.clamp(0, 320) as usize, y1.clamp(0, 240) as usize);
        if x0 < x1 && y0 < y1 {
            out.push((x0, y0, x1, y1));
        }
    }
    Some(out)
}

/// Output rows per band in [`blit`].
const BAND: usize = 8;

/// Copy screen pixels (x0, y0)..(x1, y1) of the view of the 32-bit RGBA
/// stage to the bottom screen's framebuffer (BGR8, rotated: column-major,
/// bottom row first), halving a 640×480 stage.
///
/// The framebuffer runs down columns and the stage along rows, so one of the
/// two is walked with a stride. Walking the stage by columns (5 KB per step)
/// missed the Old 3DS's 16 KB data cache on every read: about 40 ms a frame on
/// hardware, though Azahar doesn't show it. Bands of [`BAND`] output rows keep
/// the stage rows being read (one 32-byte cache line each) in the cache until
/// all of a line's pixels are used; the framebuffer gets 24-byte runs.
fn blit(bmp: &Bitmap, fb: *mut u8, view: &View, x0: usize, y0: usize, x1: usize, y1: usize) {
    let (sw, sh) = (bmp.width as usize, bmp.height as usize);
    let src = &bmp.data;
    assert!(src.len() >= sw * sh * 4);
    let fb = unsafe { std::slice::from_raw_parts_mut(fb, 320 * 240 * 3) };
    // Little-endian RGBA as one word: R in the low byte.
    let word = |i: usize| -> u32 { unsafe { (src.as_ptr().add(i * 4) as *const u32).read_unaligned() } };
    #[inline(always)]
    fn put(col: &mut [u8], o: usize, v: u32) {
        col[o] = (v >> 16) as u8;
        col[o + 1] = (v >> 8) as u8;
        col[o + 2] = v as u8;
    }
    // Per-byte average of two pixels, rounding down, in one word.
    #[inline(always)]
    fn avg(a: u32, b: u32) -> u32 {
        (a & b) + (((a ^ b) & 0xFEFE_FEFE) >> 1)
    }
    let halve = !view.zoom && sw == 640 && sh == 480;
    let one_to_one = view.zoom || (sw <= 320 && sh <= 240);
    let (ox, oy) = if view.zoom { (view.ox as usize, view.oy as usize) } else { (0, 0) };
    let (x1, y1) = (x1.min(320), y1.min(240));
    let mut band = y0;
    while band < y1 {
        let band_end = (band + BAND).min(y1);
        for x in x0..x1 {
            let col = &mut fb[x * 720..x * 720 + 720];
            for y in band..band_end {
                let o = (239 - y) * 3;
                if halve {
                    let a = (y * 2) * sw + x * 2;
                    let top = avg(word(a), word(a + 1));
                    let bottom = avg(word(a + sw), word(a + sw + 1));
                    put(col, o, avg(top, bottom));
                } else if one_to_one {
                    let (sx, sy) = (ox + x, oy + y);
                    if sx < sw && sy < sh {
                        put(col, o, word(sy * sw + sx));
                    } else {
                        col[o..o + 3].fill(0);
                    }
                } else {
                    // Other stage sizes: nearest pixel.
                    put(col, o, word((y * sh / 240) * sw + x * sw / 320));
                }
            }
        }
        band = band_end;
    }
}

// ---- Input: sampled on its own thread ----

/// A change seen by the input thread.
enum Raw {
    Down(KeyPad),
    Up(KeyPad),
    /// Stylus position on the bottom screen, or None when lifted, and when.
    Touch(Option<(u16, u16)>, Instant),
}

static CIRCLE: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
static INPUT_STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// A frame can take hundreds of milliseconds on an Old 3DS, and a tap is often
/// shorter: reading input once per frame missed the press and the release
/// alike. This thread, at a higher priority than the player, reads input every
/// 4 ms and queues every change, so each tap reaches the game.
fn spawn_input_thread() -> std::sync::mpsc::Receiver<Raw> {
    let (tx, rx) = std::sync::mpsc::channel();
    let mut prio = 0x30;
    unsafe { ctru_sys::svcGetThreadPriority(&mut prio, ctru_sys::CUR_THREAD_HANDLE) };
    std::thread::Builder::new()
        .spawn(move || {
            // Lower number = higher priority: preempt the player when due.
            unsafe { ctru_sys::svcSetThreadPriority(ctru_sys::CUR_THREAD_HANDLE, prio - 1) };
            let mut hid = Hid::new().expect("HID");
            let mut touching: Option<(u16, u16)> = None;
            while !INPUT_STOP.load(std::sync::atomic::Ordering::Relaxed) {
                hid.scan_input();
                let down = hid.keys_down() - KeyPad::TOUCH;
                let up = hid.keys_up() - KeyPad::TOUCH;
                if !down.is_empty() && tx.send(Raw::Down(down)).is_err() {
                    break;
                }
                if !up.is_empty() && tx.send(Raw::Up(up)).is_err() {
                    break;
                }
                let now = if hid.keys_held().contains(KeyPad::TOUCH) { Some(hid.touch_position()) } else { None };
                if now != touching {
                    touching = now;
                    if tx.send(Raw::Touch(now, Instant::now())).is_err() {
                        break;
                    }
                }
                let (cx, cy) = hid.circlepad_position();
                CIRCLE.store(((cx as u16 as u32) << 16) | cy as u16 as u32, std::sync::atomic::Ordering::Relaxed);
                std::thread::sleep(Duration::from_millis(4));
            }
        })
        .expect("input thread");
    rx
}

fn main() {
    ctru::set_panic_hook(true);
    // Get the panic and the buffered log onto the SD card before ctru's hook
    // stops at its error screen. try_lock: the panic may come from inside
    // the logger.
    let ctru_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        if let Ok(mut f) = LOG_FILE.try_lock() {
            if let Some(f) = f.as_mut() {
                let _ = writeln!(f, "[PANIC] {info}");
                let _ = f.flush();
            }
        }
        ctru_hook(info);
    }));
    let apt = Apt::new().expect("APT");
    let mut hid = Hid::new().expect("HID");
    let gfx = Gfx::new().expect("GFX");
    let _console = Console::new(gfx.top_screen.borrow_mut());
    *LOG_FILE.lock().unwrap() = std::fs::File::create(Path::new(ROOT).join("log.txt")).ok().map(std::io::BufWriter::new);
    log::set_logger(&LOGGER).ok();
    log::set_max_level(log::LevelFilter::Warn);
    log_line(&format!("cwd {:?}", std::env::current_dir()));
    let (heap, linear) = heap_split();
    let split = format!("heap {:.1} MiB, linear {:.1} MiB", mib(heap as usize), mib(linear as usize));
    println!("{split}");
    log_line(&split);

    println!("Mulle Meck on DirPlayer (Old 3DS build)");
    let root = PathBuf::from(ROOT).join("game");
    if !root.join("Movies").is_dir() {
        println!("\nGame files not found.\nCopy your game/ folder to\nsdmc:{}/game/\n\nPress START to quit.", ROOT);
        while apt.main_loop() {
            hid.scan_input();
            if hid.keys_down().contains(KeyPad::START) {
                return;
            }
            gfx.wait_for_vblank();
        }
        return;
    }

    match NdspSink::new() {
        Some(sink) => {
            vm_rust::player::native_audio::set_lead_time(0.25);
            vm_rust::player::native_audio::set_sink(Box::new(sink));
        }
        None => println!("No sound (NDSP failed; is the DSP firmware dumped?)"),
    }

    let t0 = Instant::now();
    let mut player = block_on(boot(&root));
    let boot_msg = vm_rust::player::reserve_player_ref(|p| {
        format!(
            "Booted in {:.1} s, heap {:.1} MiB, stage {}x{}, {} casts, frame {}",
            t0.elapsed().as_secs_f64(),
            mib(LIVE.load(std::sync::atomic::Ordering::Relaxed)),
            p.movie.rect.width(),
            p.movie.rect.height(),
            p.movie.cast_manager.casts.len(),
            p.movie.current_frame,
        )
    });
    println!("{boot_msg}");
    log_line(&boot_msg);
    println!("Touch = mouse, A = Enter, B = Backspace,\nX = keyboard, D-pad = arrows, START = quit\nR = zoom 1:1 (circle pad pans)\n");

    let mut bottom = gfx.bottom_screen.borrow_mut();
    bottom.set_double_buffering(true);
    let mut screen = BottomView::new();
    let mut pending: VecDeque<Input> = VecDeque::new();
    let mut touching: Option<(i32, i32)> = None;
    let mut view = View { zoom: false, ox: 160, oy: 120 };
    let mut last_tap = (320, 240);
    // Lifting the stylus parks the pointer off the stage one frame after the
    // release, so the game's hand cursor and rollovers (doors swinging open)
    // don't linger where the last tap was. See `PARK`.
    let mut park_pending = false;
    // Where the last tap was released, until the game has handled it: a tap
    // on an editable field (a name box) opens the system keyboard on it.
    let mut released_at: Option<(i32, i32)> = None;
    let mut last_press: Option<Instant> = None;
    let mut keyboard = SoftwareKeyboard::default();
    let mut report = Instant::now();

    // From here on only the input thread scans HID.
    drop(hid);
    let input = spawn_input_thread();

    'main: while apt.main_loop() {
        let frame_start = Instant::now();
        while let Ok(raw) = input.try_recv() {
            match raw {
                Raw::Down(keys) => {
                    if keys.contains(KeyPad::START) {
                        break 'main;
                    }
                    // R: toggle the 1:1 view, centred on the last tap.
                    if keys.contains(KeyPad::R) {
                        view.zoom = !view.zoom;
                        view.ox = last_tap.0 - 160;
                        view.oy = last_tap.1 - 120;
                    }
                    for (k, c) in pad_key(keys) {
                        pending.push_back(Input::KeyDown(k.into(), c));
                    }
                    // X: type at the caret with the system keyboard.
                    if keys.contains(KeyPad::X) {
                        keyboard.set_initial_text(None);
                        if let Ok((text, Button::Right)) = keyboard.launch(&apt, &gfx) {
                            type_text(&mut pending, "", &text);
                        }
                    }
                }
                Raw::Up(keys) => {
                    for (k, c) in pad_key(keys) {
                        pending.push_back(Input::KeyUp(k.into(), c));
                    }
                }
                // Touch → mouse, at stage coordinates.
                Raw::Touch(Some((tx, ty)), at) => {
                    let pos = view.to_stage(tx as i32, ty as i32);
                    last_tap = pos;
                    match touching {
                        None => {
                            let quick = last_press.map_or(false, |t| at.duration_since(t) < Duration::from_millis(500));
                            last_press = Some(at);
                            park_pending = false;
                            // A mouse reaches a button before it clicks it; a
                            // stylus lands and presses at once. Rollover
                            // scripts test `the mouseDown` in mouseEnter (the
                            // garage's camera and album ignore a click that
                            // "dragged in"), so hover for a frame first. Not
                            // for the second press of a double tap: the
                            // pointer is already there, and it must follow
                            // the first within 500 ms.
                            if !quick {
                                pending.push_back(Input::Hover(pos.0, pos.1));
                            }
                            pending.push_back(Input::MouseDown(pos.0, pos.1, quick));
                        }
                        Some(p) if p != pos => pending.push_back(Input::MouseMove(pos.0, pos.1)),
                        _ => {}
                    }
                    touching = Some(pos);
                }
                Raw::Touch(None, _) => {
                    if let Some(p) = touching.take() {
                        pending.push_back(Input::MouseUp(p.0, p.1));
                        park_pending = true;
                        released_at = Some(p);
                    }
                }
            }
        }
        // Circle pad pans the 1:1 view.
        if view.zoom {
            let c = CIRCLE.load(std::sync::atomic::Ordering::Relaxed);
            let (cx, cy) = ((c >> 16) as u16 as i16, c as u16 as i16);
            if cx.abs() > 20 || cy.abs() > 20 {
                view.ox += cx as i32 / 12;
                view.oy -= cy as i32 / 12;
            }
        }

        // The release has had its frame (the game reads the pointer in
        // mouseUp, e.g. to drop a part), and no new tap is waiting.
        if park_pending && pending.is_empty() && touching.is_none() {
            park_pending = false;
            if !steers_by_pointer() {
                pending.push_back(Input::MouseMove(PARK.0, PARK.1));
            }
        }

        // Moves go through at once; a press or a release (mouse or key) ends
        // the batch, so the game gets a frame between them, as with a real
        // mouse and keyboard.
        block_on(async {
            while let Some(ev) = pending.pop_front() {
                let is_edge = !matches!(ev, Input::MouseMove(..));  // Hover ends the batch too
                let was_up = matches!(ev, Input::MouseUp(..));
                let t = Instant::now();
                apply(&mut player, ev).await;
                prof::add(prof::INPUT, t);
                // A double tap's second press follows the first release in the
                // same batch, so the two presses reach DirPlayer one frame apart
                // rather than two: `the doubleClick` needs them within 500 ms.
                if was_up && matches!(pending.front(), Some(Input::MouseDown(_, _, true))) {
                    continue;
                }
                if is_edge {
                    break;
                }
            }
            tick().await;
        });
        if let Some(p) = released_at {
            if !pending.iter().any(|e| matches!(e, Input::MouseUp(..))) {
                released_at = None;
                let text = vm_rust::player::reserve_player_ref(|pl| vm_rust::player::keyboard_events::editable_text_at(pl, p.0, p.1));
                if let Some(text) = text {
                    edit_with_keyboard(&mut keyboard, &apt, &gfx, &mut pending, &text);
                }
            }
        }
        pump_audio();

        draw(&mut screen, bottom.raw_framebuffer().ptr, &mut view);
        let t = Instant::now();
        bottom.flush_buffers();
        bottom.swap_buffers();
        prof::add(prof::SWAP, t);
        pump_audio();

        let target_ms = tempo_ms();
        if report.elapsed() >= Duration::from_secs(5) {
            report = Instant::now();
            if let Some((line, short)) = prof::report(target_ms) {
                let where_ = format!(
                    " heap {:.1}/{:.1}M f{} {}",
                    mib(LIVE.load(std::sync::atomic::Ordering::Relaxed)),
                    mib(PEAK.load(std::sync::atomic::Ordering::Relaxed)),
                    vm_rust::player::reserve_player_ref(|p| p.movie.current_frame),
                    vm_rust::player::reserve_player_ref(|p| p.movie.file_name.clone()),
                );
                println!("{short}{where_}");
                log_line(&format!("{line}{where_}"));
                flush_log();
            }
        }

        // Keep to the movie's tempo, playing sound meanwhile. Time left over
        // here is slack: the frame was faster than the tempo asks.
        let t = Instant::now();
        let budget = Duration::from_millis(target_ms);
        while frame_start.elapsed() < budget {
            block_on(run_tasks());
            vm_rust::player::native_audio::pump();
            std::thread::sleep(Duration::from_millis(2));
        }
        prof::add(prof::WAIT, t);
        prof::end_frame(frame_start);
    }
    // Quit the way the game's own quit key does (`systemKeys` in the `00`
    // cast): `killall` kills `gMulleGlobals`, whose `kill` saves the player.
    // Covers START and closing from the HOME menu.
    for call in ["stopMovie()", "killall()"] {
        if let Err(e) = block_on(player.eval_datum(call)) {
            log_line(&format!("quit: {call} failed: {}", e.message));
        }
    }
    INPUT_STOP.store(true, std::sync::atomic::Ordering::Relaxed);
    flush_log();
}
