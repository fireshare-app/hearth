//! A small picture of what is recorded, once a second. OBS has the frame on the graphics card
//! already: it is drawn once more in small there, and only that comes back.
use crate::engine::P;
use crate::obs::Obs;
use base64::Engine;
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const WIDTH: u32 = 480;
const BGRA: i32 = 5;
const HALF_FLOATS: i32 = 9;
/// Where 1 is 80 nits, and more is brighter than that.
const SCRGB: i32 = 3;

/// How much of a picture has to be HDR for it to be: a stray pixel doesn't count.
pub const HDR_LEAST: f32 = 1.0 / 5000.0;

/// Its pixels, in rows of BGRA, each `row` bytes. Half floats of RGBA when it's of a `Glance`.
#[derive(Clone)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    row: usize,
    pixels: Vec<u8>,
}

impl Picture {
    /// Nothing to see in it. A dark cave isn't black: some of it is always a little lit. The
    /// few lit pixels in the round corners Windows gives a window don't count.
    pub fn is_black(&self) -> bool {
        let lit = self.pixels.chunks(self.row).flat_map(|r| r[..self.width as usize * 4].chunks(4)).filter(|p| p[..3].iter().any(|v| *v >= 4)).count();
        lit <= (self.width * self.height / 2000) as usize
    }

    /// Whether something in it only exists in HDR: brighter than plain white, which is this many
    /// nits, or of a colour that normal ones can't be mixed to. A stray pixel doesn't count.
    pub fn is_hdr(&self, white: f32) -> bool {
        self.beyond(white) > HDR_LEAST
    }

    /// How much of it that is, from 0 to 1.
    pub fn beyond(&self, white: f32) -> f32 {
        let most = white / 80.0 * 1.05;
        let beyond = |p: &[u8]| p[..6].as_chunks::<2>().0.iter().map(|b| half(*b)).any(|v| v > most || v < -0.02);
        self.pixels.chunks(self.row).flat_map(|r| r[..self.width as usize * 8].chunks(8)).filter(|p| beyond(p)).count() as f32 / (self.width * self.height).max(1) as f32
    }

    /// As an address an <img> takes.
    pub fn jpeg(&self) -> Option<String> {
        let tight: Vec<u8> = self.pixels.chunks(self.row).flat_map(|r| &r[..self.width as usize * 4]).copied().collect();
        let mut out = Vec::new();
        jpeg_encoder::Encoder::new(&mut out, 82).encode(&tight, self.width as u16, self.height as u16, jpeg_encoder::ColorType::Bgra).ok()?;
        Some(format!("data:image/jpeg;base64,{}", base64::engine::general_purpose::STANDARD.encode(out)))
    }
}

fn half(b: [u8; 2]) -> f32 {
    let v = u16::from_le_bytes(b);
    let (sign, power, rest) = (if v >> 15 == 1 { -1.0 } else { 1.0 }, (v >> 10 & 31) as i32, (v & 1023) as f32 / 1024.0);
    sign * match power {
        0 => rest * 2f32.powi(-14),
        31 => 0.0, // no number at all
        _ => (1.0 + rest) * 2f32.powi(power - 15),
    }
}

struct Inside {
    obs: &'static Obs,
    /// This source as it comes, instead of what is recorded.
    of: Option<P>,
    canvas: (u32, u32),
    size: (u32, u32),
    drawing: P,
    waiting: P,
    /// Frames until the one that was drawn has come back, so nothing waits for it.
    left: u32,
    next: Instant,
    to: Sender<Picture>,
}

pub struct Pictures {
    // OBS's own thread uses this from `new` to `drop`, and nobody else does.
    inside: *mut Inside,
    obs: &'static Obs,
    pub taken: Receiver<Picture>,
}

impl Pictures {
    pub fn new(obs: &'static Obs, canvas: (u32, u32)) -> Pictures {
        Pictures::make(obs, canvas, None)
    }

    /// Of one source with all its brightness, also while the recording doesn't show it.
    pub fn glance(obs: &'static Obs, canvas: (u32, u32), source: P) -> Pictures {
        unsafe { (obs.obs_source_inc_showing)(source) };
        Pictures::make(obs, canvas, Some(source))
    }

    fn make(obs: &'static Obs, canvas: (u32, u32), of: Option<P>) -> Pictures {
        let (to, taken) = channel();
        let kind = if of.is_some() { HALF_FLOATS } else { BGRA };
        let size = (WIDTH, (WIDTH * canvas.1 / canvas.0.max(1)).clamp(2, 1080));
        unsafe {
            (obs.obs_enter_graphics)();
            let (drawing, waiting) = ((obs.gs_texrender_create)(kind, 0), (obs.gs_stagesurface_create)(size.0, size.1, kind));
            (obs.obs_leave_graphics)();
            let inside = Box::into_raw(Box::new(Inside { obs, of, canvas, size, drawing, waiting, left: 0, next: Instant::now(), to }));
            (obs.obs_add_main_rendered_callback)(drawn, inside.cast());
            Pictures { inside, obs, taken }
        }
    }
}

impl Drop for Pictures {
    fn drop(&mut self) {
        unsafe {
            (self.obs.obs_remove_main_rendered_callback)(drawn, self.inside.cast());
            let inside = Box::from_raw(self.inside);
            (self.obs.obs_enter_graphics)();
            (self.obs.gs_texrender_destroy)(inside.drawing);
            (self.obs.gs_stagesurface_destroy)(inside.waiting);
            (self.obs.obs_leave_graphics)();
            if let Some(source) = inside.of {
                (self.obs.obs_source_dec_showing)(source);
            }
        }
    }
}

/// After each frame, on OBS's graphics thread.
unsafe extern "C" fn drawn(inside: P) {
    let i = unsafe { &mut *inside.cast::<Inside>() };
    if i.drawing.is_null() || i.waiting.is_null() {
        return;
    }
    let (obs, (w, h)) = (i.obs, i.size);
    unsafe {
        if i.left > 0 {
            i.left -= 1;
            let (mut data, mut row) = (null_mut(), 0u32);
            if i.left == 0 && (obs.gs_stagesurface_map)(i.waiting, &mut data, &mut row) {
                if !data.is_null() && row >= w * if i.of.is_some() { 8 } else { 4 } {
                    let pixels = std::slice::from_raw_parts(data, row as usize * h as usize).to_vec();
                    let _ = i.to.send(Picture { width: w, height: h, row: row as usize, pixels });
                }
                (obs.gs_stagesurface_unmap)(i.waiting);
            }
            return;
        }
        if Instant::now() < i.next {
            return;
        }
        i.next = Instant::now() + Duration::from_secs(1);
        // A window that isn't found yet has no size.
        let across = i.of.map_or(i.canvas, |s| ((obs.obs_source_get_width)(s), (obs.obs_source_get_height)(s)));
        if across.0 == 0 || across.1 == 0 {
            return;
        }
        (obs.gs_texrender_reset)(i.drawing);
        if if i.of.is_some() { (obs.gs_texrender_begin_with_color_space)(i.drawing, w, h, SCRGB) } else { (obs.gs_texrender_begin)(i.drawing, w, h) } {
            (obs.gs_clear)(1, &[0.0, 0.0, 0.0, 1.0], 0.0, 0);
            (obs.gs_ortho)(0.0, across.0 as f32, 0.0, across.1 as f32, -100.0, 100.0);
            match i.of {
                Some(source) => (obs.obs_source_video_render)(source),
                None => (obs.obs_render_main_texture)(),
            }
            (obs.gs_texrender_end)(i.drawing);
            (obs.gs_stage_texture)(i.waiting, (obs.gs_texrender_get_texture)(i.drawing));
            i.left = 4;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brighter_than_white() {
        assert_eq!([0x3C00u16, 0x4248, 0xB800, 0x0000, 0x7C00].map(|v| half(v.to_le_bytes())), [1.0, 3.140625, -0.5, 0.0, 0.0]);
        // 100 by 100 of plain white, at 240 nits: 3 in those numbers.
        let one = |v: u16| [v, v, v, 0x3C00].map(u16::to_le_bytes).concat();
        let mut p = Picture { width: 100, height: 100, row: 808, pixels: vec![0; 808 * 100] };
        p.pixels.chunks_mut(808).for_each(|r| r[..800].copy_from_slice(&one(0x4200).repeat(100)));
        assert!(!p.is_hdr(240.0) && p.is_hdr(200.0));
        // One bright pixel is nothing, a few are a lamp. So are colours below nothing.
        p.pixels[..8].copy_from_slice(&one(0x4800));
        assert!(!p.is_hdr(240.0));
        p.pixels[..32].copy_from_slice(&one(0x4800).repeat(4));
        assert!(p.is_hdr(240.0));
        p.pixels[..32].copy_from_slice(&one(0xB400).repeat(4));
        assert!(p.is_hdr(240.0));
    }

    #[test]
    fn black() {
        // Two pixels a row and four bytes nobody looks at.
        let of = |v: u8| Picture { width: 2, height: 2, row: 12, pixels: [[v, v, v, 255, v, v, v, 255, 9, 9, 9, 9]; 2].concat() };
        assert!(of(0).is_black() && of(3).is_black() && !of(12).is_black());
        let mut corners = Picture { width: 480, height: 270, row: 480 * 4, pixels: vec![0; 480 * 4 * 270] };
        corners.pixels[..40].fill(90);
        assert!(corners.is_black());
        corners.pixels[..400].fill(90);
        assert!(!corners.is_black());
        let mut one = of(0);
        one.pixels[12 + 5] = 90;
        assert!(!one.is_black());
        assert!(one.jpeg().unwrap().starts_with("data:image/jpeg;base64,/9j/"));
    }
}
