//! Stage → 3DS bottom screen: render the 640×480 stage in software, then
//! average each 2×2 block into one pixel of a 320×240 image.

use std::path::Path;

use vm_rust::player::bitmap::bitmap::{get_system_default_palette, Bitmap, PaletteRef};
use vm_rust::player::reserve_player_mut;
use vm_rust::rendering::render_stage_to_bitmap;

pub const W: usize = 320;
pub const H: usize = 240;

pub struct Downscaled {
    stage: Option<Bitmap>,
    /// 320×240 RGBA.
    pub pixels: Vec<u8>,
    /// Time spent compositing the 640×480 stage, per frame (the rest of
    /// `render` is the 2×2 downscale).
    pub composite_ms: Vec<f64>,
}

impl Downscaled {
    pub fn new() -> Self {
        Self { stage: None, pixels: vec![0; W * H * 4], composite_ms: Vec::new() }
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
            render_stage_to_bitmap(player, stage, None);
        });
        self.composite_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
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

    pub fn save_png(&self, path: &Path) {
        image::save_buffer(path, &self.pixels, W as u32, H as u32, image::ExtendedColorType::Rgba8).unwrap();
    }
}
