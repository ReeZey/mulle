//! Stage → 3DS bottom screen: render the 640×480 stage in software, then
//! average each 2×2 block into one pixel of a 320×240 image.

use std::path::Path;

use vm_rust::player::bitmap::bitmap::{get_system_default_palette, Bitmap, PaletteRef};
use vm_rust::player::reserve_player_mut;
use vm_rust::rendering::render_stage_to_bitmap;
use vm_rust::rendering_damage::{Damage, StageDamage};

pub const W: usize = 320;
pub const H: usize = 240;

pub struct Downscaled {
    stage: Option<Bitmap>,
    /// 320×240 RGBA.
    pub pixels: Vec<u8>,
    /// Time spent compositing the 640×480 stage, per frame (the rest of
    /// `render` is the 2×2 downscale).
    pub composite_ms: Vec<f64>,
    /// Redraw only what changed (`MULLE_DAMAGE=0` turns it off).
    damage: Option<StageDamage>,
    /// `MULLE_DAMAGE_CHECK=1`: also render each frame in full and compare.
    check: Option<Bitmap>,
    pub check_frames: usize,
    pub check_failures: usize,
    /// Frames redrawn in full / in part / not at all, and the area redrawn.
    pub damage_counts: [usize; 3],
    pub damage_area: u64,
}

impl Downscaled {
    pub fn new() -> Self {
        let on = |k: &str, d: bool| std::env::var(k).map(|v| v != "0").unwrap_or(d);
        Self {
            stage: None,
            pixels: vec![0; W * H * 4],
            composite_ms: Vec::new(),
            damage: on("MULLE_DAMAGE", true).then(StageDamage::new),
            check: None,
            check_frames: 0,
            check_failures: 0,
            damage_counts: [0; 3],
            damage_area: 0,
        }
    }

    pub fn render(&mut self) {
        let t0 = std::time::Instant::now();
        reserve_player_mut(|player| {
            let w = player.movie.rect.width() as u16;
            let h = player.movie.rect.height() as u16;
            let stage = match &mut self.stage {
                Some(b) if b.width == w && b.height == h => b,
                slot => slot.insert(Bitmap::new(w, h, 32, 32, 0, PaletteRef::BuiltIn(get_system_default_palette()))),
            };
            match &mut self.damage {
                Some(d) => match d.render(player, stage) {
                    Damage::Full => {
                        self.damage_counts[0] += 1;
                        if std::env::var("MULLE_DAMAGE_LOG").is_ok_and(|v| v != "0") {
                            eprintln!("full redraw f{}: {}", player.movie.current_frame, d.full_reason);
                        }
                    }
                    Damage::Rects(r) => {
                        if std::env::var("MULLE_DAMAGE_LOG").is_ok_and(|v| v == "2") {
                            let v: Vec<_> = r.iter().map(|r| (r.left, r.top, r.right, r.bottom)).collect();
                            eprintln!("partial f{}: {:?}", player.movie.current_frame, v);
                        }
                        self.damage_counts[1] += 1;
                        self.damage_area += r.iter().map(|r| (r.width() * r.height()) as u64).sum::<u64>();
                    }
                    Damage::None => self.damage_counts[2] += 1,
                },
                None => render_stage_to_bitmap(player, stage, None),
            }
        });
        self.composite_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
        if self.damage.is_some() && std::env::var("MULLE_DAMAGE_CHECK").is_ok_and(|v| v != "0") {
            self.compare_with_full();
        }
        let stage = self.stage.as_ref().unwrap();
        let (sw, sh) = (stage.width as usize, stage.height as usize);
        let src = &stage.data;
        // Map the stage onto 320×240 by box-averaging; exact 2×2 for 640×480.
        for y in 0..H {
            let y0 = y * sh / H;
            let y1 = ((y + 1) * sh / H).max(y0 + 1).min(sh);
            for x in 0..W {
                let x0 = x * sw / W;
                let x1 = ((x + 1) * sw / W).max(x0 + 1).min(sw);
                let mut acc = [0u32; 4];
                for sy in y0..y1 {
                    let row = sy * sw * 4;
                    for sx in x0..x1 {
                        let o = row + sx * 4;
                        for c in 0..4 {
                            acc[c] += src[o + c] as u32;
                        }
                    }
                }
                let n = ((y1 - y0) * (x1 - x0)) as u32;
                let o = (y * W + x) * 4;
                for c in 0..4 {
                    self.pixels[o + c] = (acc[c] / n) as u8;
                }
                self.pixels[o + 3] = 255;
            }
        }
    }

    /// Render the frame from scratch and compare it with the incremental one.
    fn compare_with_full(&mut self) {
        let stage = self.stage.as_ref().unwrap();
        let full = self.check.get_or_insert_with(|| {
            Bitmap::new(stage.width, stage.height, 32, 32, 0, PaletteRef::BuiltIn(get_system_default_palette()))
        });
        if full.width != stage.width || full.height != stage.height {
            *full = Bitmap::new(stage.width, stage.height, 32, 32, 0, PaletteRef::BuiltIn(get_system_default_palette()));
        }
        reserve_player_mut(|player| render_stage_to_bitmap(player, full, None));
        self.check_frames += 1;
        if full.data != stage.data {
            self.check_failures += 1;
            let w = stage.width as usize;
            let (mut x0, mut y0, mut x1, mut y1, mut n) = (usize::MAX, usize::MAX, 0, 0, 0);
            for (i, (a, b)) in full.data.chunks(4).zip(stage.data.chunks(4)).enumerate() {
                if a != b {
                    let (x, y) = (i % w, i / w);
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x + 1);
                    y1 = y1.max(y + 1);
                    n += 1;
                }
            }
            let (frame, movie) = vm_rust::player::reserve_player_ref(|p| (p.movie.current_frame, p.movie.file_name.clone()));
            eprintln!("damage check: {movie} f{frame}: {n} pixels differ in ({x0},{y0})-({x1},{y1})");
            if self.check_failures <= 5 {
                let dir = std::env::var("MULLE_DAMAGE_CHECK_DIR").unwrap_or_else(|_| ".".into());
                let save = |b: &Bitmap, name: &str| {
                    let p = Path::new(&dir).join(format!("damage-{}-{name}.png", self.check_failures));
                    image::save_buffer(&p, &b.data, b.width as u32, b.height as u32, image::ExtendedColorType::Rgba8).ok();
                };
                save(stage, "incremental");
                save(full, "full");
            }
            // Carry on from the correct image.
            let stage = self.stage.as_mut().unwrap();
            stage.data.copy_from_slice(&full.data);
            if let Some(d) = &mut self.damage {
                d.invalidate();
            }
        }
    }

    pub fn save_png(&self, path: &Path) {
        image::save_buffer(path, &self.pixels, W as u32, H as u32, image::ExtendedColorType::Rgba8).unwrap();
    }
}
