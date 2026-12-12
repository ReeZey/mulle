//! Interactive desktop mode: a window showing the 3DS bottom screen (320×240,
//! scaled up), the mouse acting as the stylus, the keyboard for name entry
//! and driving, and SDL audio. Keys: F1 toggles nearest/smooth scaling of
//! the window, F2 prints memory use, F12 saves a screenshot.

use std::time::{Duration, Instant};

use sdl2::audio::{AudioQueue, AudioSpecDesired};
use sdl2::event::Event;
use sdl2::keyboard::Keycode;
use sdl2::mouse::MouseButton;
use sdl2::pixels::PixelFormatEnum;

use vm_rust::player::native_audio::{self, AudioSink};
use vm_rust::player::testing_shared::TestHarness;

use crate::stage::{self, Downscaled};

const AUDIO_RATE: i32 = 32728; // the 3DS DSP's native rate

struct SdlSink(AudioQueue<i16>);

impl AudioSink for SdlSink {
    fn sample_rate(&self) -> u32 {
        self.0.spec().freq as u32
    }
    fn queued_frames(&self) -> usize {
        self.0.size() as usize / 4
    }
    fn queue(&mut self, frames: &[i16]) {
        let _ = self.0.queue_audio(frames);
    }
}

/// Browser-style (key, keyCode) for keys that are not text.
fn special_key(k: Keycode) -> Option<(&'static str, u16)> {
    Some(match k {
        Keycode::Return | Keycode::KpEnter => ("Enter", 13),
        Keycode::Backspace => ("Backspace", 8),
        Keycode::Tab => ("Tab", 9),
        Keycode::Escape => ("Escape", 27),
        Keycode::Left => ("ArrowLeft", 37),
        Keycode::Up => ("ArrowUp", 38),
        Keycode::Right => ("ArrowRight", 39),
        Keycode::Down => ("ArrowDown", 40),
        Keycode::Delete => ("Delete", 46),
        _ => return None,
    })
}

pub async fn run(scale: u32) {
    let sdl = sdl2::init().expect("SDL init");
    let video = sdl.video().expect("SDL video");
    let audio = sdl.audio().expect("SDL audio");

    let queue: AudioQueue<i16> = audio
        .open_queue(None, &AudioSpecDesired { freq: Some(AUDIO_RATE), channels: Some(2), samples: Some(512) })
        .expect("SDL audio queue");
    queue.resume();
    native_audio::set_sink(Box::new(SdlSink(queue)));

    let root = crate::game_root();
    let mut player = crate::boot(&root).await;

    let window = video
        .window("Mulle Meck — 3DS bottom screen (320×240)", stage::W as u32 * scale, stage::H as u32 * scale)
        .position_centered()
        .resizable()
        .build()
        .expect("window");
    let mut canvas = window.into_canvas().present_vsync().build().expect("canvas");
    canvas.set_logical_size(stage::W as u32, stage::H as u32).unwrap();
    let creator = canvas.texture_creator();
    let mut tex = creator
        .create_texture_streaming(PixelFormatEnum::ABGR8888, stage::W as u32, stage::H as u32)
        .unwrap();
    video.text_input().start();

    let mut events = sdl.event_pump().unwrap();
    let mut out = Downscaled::new();
    let mut next_frame = Instant::now();
    let mut smooth = false;
    let mut shot = 0;
    let mut frame_times: Vec<f64> = Vec::new();

    // Window pixels → stage pixels (the stage is 2× the 3DS screen).
    let to_stage = |canvas: &sdl2::render::WindowCanvas, x: i32, y: i32| {
        let (w, h) = canvas.output_size().unwrap();
        let sx = (x as f64 * 640.0 / w as f64) as i32;
        let sy = (y as f64 * 480.0 / h as f64) as i32;
        (sx.clamp(0, 639), sy.clamp(0, 479))
    };

    'main: loop {
        for ev in events.poll_iter() {
            match ev {
                Event::Quit { .. } => break 'main,
                Event::MouseMotion { x, y, .. } => {
                    let (sx, sy) = to_stage(&canvas, x, y);
                    player.mouse_move(sx, sy).await;
                }
                Event::MouseButtonDown { mouse_btn: MouseButton::Left, x, y, .. } => {
                    let (sx, sy) = to_stage(&canvas, x, y);
                    player.mouse_down(sx, sy).await;
                }
                Event::MouseButtonUp { mouse_btn: MouseButton::Left, x, y, .. } => {
                    let (sx, sy) = to_stage(&canvas, x, y);
                    player.mouse_up(sx, sy).await;
                }
                Event::TextInput { text, .. } => {
                    for ch in text.chars() {
                        let code = ch.to_uppercase().next().unwrap_or(ch) as u32 as u16;
                        player.key_down(&ch.to_string(), code).await;
                        player.key_up(&ch.to_string(), code).await;
                    }
                }
                Event::KeyDown { keycode: Some(k), .. } => match k {
                    Keycode::F1 => {
                        smooth = !smooth;
                        sdl2::hint::set("SDL_RENDER_SCALE_QUALITY", if smooth { "1" } else { "0" });
                        tex = creator
                            .create_texture_streaming(PixelFormatEnum::ABGR8888, stage::W as u32, stage::H as u32)
                            .unwrap();
                    }
                    Keycode::F2 => {
                        let (rss, hwm) = crate::mem_kib();
                        eprintln!("memory: now {} MiB, peak {} MiB, live heap {} MiB",
                            rss / 1024, hwm / 1024, crate::live_heap_mib());
                        eprint!("{}", vm_rust::player::reserve_player_ref(|p| vm_rust::player::mem_report::memory_report(p)));
                    }
                    Keycode::F12 => {
                        shot += 1;
                        let p = std::path::PathBuf::from(format!("mulle-{shot:03}.png"));
                        out.save_png(&p);
                        eprintln!("saved {}", p.display());
                    }
                    _ => {
                        if let Some((key, code)) = special_key(k) {
                            player.key_down(key, code).await;
                        }
                    }
                },
                Event::KeyUp { keycode: Some(k), .. } => {
                    if let Some((key, code)) = special_key(k) {
                        player.key_up(key, code).await;
                    }
                }
                _ => {}
            }
        }

        native_audio::pump();
        let now = Instant::now();
        if now >= next_frame {
            let t = Instant::now();
            crate::tick().await;
            out.render();
            frame_times.push(t.elapsed().as_secs_f64() * 1000.0);
            if frame_times.len() == 120 {
                frame_times.sort_by(|a, b| a.partial_cmp(b).unwrap());
                eprintln!("frame (tick+render+scale) ms: median {:.1}, p95 {:.1}", frame_times[60], frame_times[114]);
                frame_times.clear();
            }
            tex.update(None, &out.pixels, stage::W * 4).unwrap();
            canvas.copy(&tex, None, None).unwrap();
            canvas.present();
            let tempo = Duration::from_millis(crate::tempo_ms());
            next_frame += tempo;
            if next_frame < now {
                next_frame = now + tempo;
            }
        }
        crate::run_tasks().await;
        native_audio::pump();
        std::thread::sleep(Duration::from_millis(1));
    }
    crate::quit_game(&player).await;
}
