//! A living field, drawn three ways. The streams are contour lines of a
//! stream function that keeps evolving (domain-warped sines, each term on its
//! own slow clock), so the lines breathe, merge and part; the pointer adds a
//! soft vortex the lines wrap around. Colour comes from large regions that
//! drift on a slower clock still.
//!
//!   dots    one dot per grid cell, on the stream lines
//!   dither  the field as a 4x4 Bayer-dithered pixel image, scaled up crisp
//!   ascii   a character grid: stream direction as - / | \, and now and then
//!           a red question mark in the bright bands
//!
//! With `sinks` the field rises from the bottom as `progress` grows and
//! drains into those points, where packs of ringed discs bloom.
//! Off screen it stops; under reduced motion it draws on scroll only.

use leptos::prelude::*;

use super::theme::{FieldMode, Look};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

#[component]
pub fn Field(
    class: &'static str,
    #[prop(into)] mode: Signal<FieldMode>,
    #[prop(into, optional)] quiet: MaybeProp<Vec<Rect>>,
    #[prop(default = 3.0)] seed: f64,
    #[prop(into, optional)] bands: MaybeProp<f64>,
    #[prop(default = 1.0)] speed: f64,
    #[prop(into, optional)] sinks: MaybeProp<Vec<(f64, f64)>>,
    #[prop(optional)] progress: Option<RwSignal<f64>>,
) -> impl IntoView {
    let cv = NodeRef::<leptos::html::Canvas>::new();
    #[cfg(feature = "hydrate")]
    {
        let look = expect_context::<Look>();
        Effect::new(move |_| {
            let Some(canvas) = cv.get() else { return };
            let opts = engine::Opts {
                mode: mode.get(),
                palette: look.theme.with(|t| t.palette.clone()),
                quiet: quiet.get().unwrap_or_default(),
                sinks: sinks.get().unwrap_or_default(),
                bands: bands.get().unwrap_or(34.0),
                seed,
                speed,
                progress,
            };
            let stop = engine::start(canvas, opts);
            super::fx::keep(stop);
        });
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = (mode, quiet, seed, bands, speed, sinks, progress, use_context::<Look>());
    view! { <canvas class=class node_ref=cv aria-hidden="true"></canvas> }
}

#[cfg(feature = "hydrate")]
mod engine {
    use std::cell::{Cell, RefCell};
    use std::f64::consts::PI;
    use std::rc::Rc;

    use leptos::prelude::*;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::{Clamped, JsCast};
    use web_sys::{CanvasRenderingContext2d as Ctx, HtmlCanvasElement as Cv};

    use super::super::fx;
    use super::super::theme::{palette, FieldMode};
    use super::Rect;

    pub struct Opts {
        pub mode: FieldMode,
        pub palette: String,
        pub quiet: Vec<Rect>,
        pub sinks: Vec<(f64, f64)>,
        pub bands: f64,
        pub seed: f64,
        pub speed: f64,
        pub progress: Option<RwSignal<f64>>,
    }

    const BAYER: [f64; 16] = {
        let v = [0, 8, 2, 10, 12, 4, 14, 6, 3, 11, 1, 9, 15, 7, 13, 5];
        let mut o = [0.0; 16];
        let mut i = 0;
        while i < 16 {
            o[i] = (v[i] as f64 + 0.5) / 16.0;
            i += 1;
        }
        o
    };
    const GLYPHS: [&str; 16] = [" ", ".", "·", ":", "-", "=", "+", "/", "|", "\\", "*", "?", "#", "o", "@", "O"];

    // colour indices into `css` / `rgb`
    const CREAM: usize = 0;
    const TEAL: [usize; 3] = [1, 2, 3];
    const GREEN: [usize; 3] = [4, 5, 6];
    const RED: [usize; 3] = [7, 8, 9];
    const MUSTARD: usize = 10;
    const DIM: usize = 11;

    struct Disc {
        x: f64,
        y: f64,
        r: f64,
        c: usize,
        c2: usize,
        k: u32,
        at: f64,
    }
    struct Bloom {
        x: f64,
        y: f64,
        r: f64,
        discs: Vec<Disc>,
    }
    enum Hit {
        Out,
        Gap,
        In(usize, u32),
    }

    struct Eng {
        o: Opts,
        cv: Cv,
        ctx: Ctx,
        off: Cv,
        octx: Ctx,
        atlas: Cv,
        actx: Ctx,
        w: f64,
        h: f64,
        dpr: f64,
        cw: f64,
        ch: f64,
        clock: f64,
        last: f64,
        visible: bool,
        still: bool,
        ptr: [f64; 6],
        css: Vec<String>,
        rgb: Vec<[u8; 3]>,
        ground: [u8; 3],
        ground_css: String,
        blooms: Vec<Bloom>,
        buf: Vec<u8>,
        raf: Option<i32>,
    }

    fn hex(c: &str) -> [u8; 3] {
        let n = u32::from_str_radix(c.trim_start_matches('#'), 16).unwrap_or(0);
        [(n >> 16) as u8, (n >> 8) as u8, n as u8]
    }

    fn canvas() -> Option<(Cv, Ctx)> {
        let c = fx::doc()?.create_element("canvas").ok()?.dyn_into::<Cv>().ok()?;
        let x = c.get_context("2d").ok()??.dyn_into::<Ctx>().ok()?;
        Some((c, x))
    }

    impl Eng {
        fn quiet_at(&self, x: f64, y: f64) -> f64 {
            for q in &self.o.quiet {
                let dx = (q.x * self.w - x).max(0.0).max(x - (q.x + q.w) * self.w);
                let dy = (q.y * self.h - y).max(0.0).max(y - (q.y + q.h) * self.h);
                let d = dx.hypot(dy);
                if d < 1.0 {
                    return 1.0;
                }
                if d < 70.0 {
                    return 1.0 - d / 70.0;
                }
            }
            0.0
        }

        fn build_discs(&mut self) {
            self.blooms.clear();
            if self.o.sinks.is_empty() {
                return;
            }
            let mut s0: u64 = (self.o.seed as u64) * 9973 + 1;
            let mut rnd = move || {
                s0 = (s0 * 16807) % 2_147_483_647;
                s0 as f64 / 2_147_483_647.0
            };
            let cols = [CREAM, RED[0], RED[1], MUSTARD, TEAL[0], CREAM, MUSTARD, TEAL[1]];
            let n = self.o.sinks.len() as f64;
            let big = if self.o.mode == FieldMode::Ascii { 1.9 } else { 1.0 };
            for &(sx, sy) in &self.o.sinks {
                let (x, y) = (sx * self.w, sy * self.h);
                let rb = (self.w / n * 0.42).min(self.h * 0.2);
                let mut discs: Vec<Disc> = Vec::new();
                let cap = if big > 1.0 { 26 } else { 70 };
                for _ in 0..2500 {
                    if discs.len() >= cap {
                        break;
                    }
                    let a = rnd() * PI * 2.0;
                    let d = rnd().sqrt() * rb;
                    let dx = x + a.cos() * d;
                    let dy = y + a.sin() * d * 0.82;
                    let rr = ((1.0 - d / rb) * rb * 0.2 + 5.0 + rnd() * 6.0).max(5.0) * big;
                    if discs.iter().any(|o| (o.x - dx).hypot(o.y - dy) < o.r + rr + 2.0) {
                        continue;
                    }
                    let c = cols[(rnd() * cols.len() as f64) as usize % cols.len()];
                    let c2 = cols[(rnd() * cols.len() as f64) as usize % cols.len()];
                    let k = 1 + (rnd() * 3.0) as u32;
                    let at = 0.58 + d / rb * 0.26 + rnd() * 0.06;
                    discs.push(Disc { x: dx, y: dy, r: rr, c, c2, k, at });
                }
                self.blooms.push(Bloom { x, y, r: rb, discs });
            }
        }

        fn bloom_at(&self, x: f64, y: f64, pr: f64) -> Hit {
            for b in &self.blooms {
                let (dx0, dy0) = (x - b.x, y - b.y);
                if dx0 * dx0 + dy0 * dy0 > (b.r * 1.15).powi(2) {
                    continue;
                }
                for o in &b.discs {
                    let s = ((pr - o.at) / 0.1).clamp(0.0, 1.0);
                    if s <= 0.0 {
                        continue;
                    }
                    let r = o.r * (0.35 + 0.65 * s);
                    let d = (x - o.x).hypot(y - o.y);
                    if d >= r {
                        continue;
                    }
                    let ring = ((d / r) * f64::from(o.k * 2 + 1)) as u32;
                    if ring % 2 == 1 {
                        return Hit::Gap;
                    }
                    return Hit::In(if (ring / 2) % 2 == 1 { o.c2 } else { o.c }, ring);
                }
            }
            Hit::Out
        }

        fn size(&mut self) {
            let r = self.cv.get_bounding_client_rect();
            self.w = r.width().round().max(1.0);
            self.h = r.height().round().max(1.0);
            self.dpr = fx::win().map_or(1.0, |w| w.device_pixel_ratio()).min(2.0);
            self.cv.set_width((self.w * self.dpr).round() as u32);
            self.cv.set_height((self.h * self.dpr).round() as u32);
            self.build_discs();
            if self.o.mode == FieldMode::Ascii {
                self.cw = if self.w < 700.0 { 7.0 } else { 8.0 };
                self.ch = (self.cw * 1.75).round();
                let fs = (self.cw * 1.5).round();
                let d = self.dpr;
                self.atlas.set_width((GLYPHS.len() as f64 * self.cw * d).ceil() as u32);
                self.atlas.set_height((self.css.len() as f64 * self.ch * d).ceil() as u32);
                let a = &self.actx;
                let _ = a.set_transform(d, 0.0, 0.0, d, 0.0, 0.0);
                a.clear_rect(0.0, 0.0, f64::from(self.atlas.width()), f64::from(self.atlas.height()));
                a.set_font(&format!("500 {fs}px \"IBM Plex Mono\", ui-monospace, monospace"));
                a.set_text_align("center");
                a.set_text_baseline("middle");
                for (row, c) in self.css.iter().enumerate() {
                    a.set_fill_style_str(c);
                    for (col, g) in GLYPHS.iter().enumerate() {
                        let _ = a.fill_text(g, col as f64 * self.cw + self.cw / 2.0, row as f64 * self.ch + self.ch / 2.0 + 1.0);
                    }
                }
            }
        }

        fn draw(&mut self, now: f64) {
            let dt = if self.last > 0.0 { ((now - self.last) / 1000.0).min(0.05) } else { 0.0 };
            self.last = now;
            self.clock += dt * self.o.speed;
            let p = &mut self.ptr;
            p[0] += (p[2] - p[0]) * 0.12;
            p[1] += (p[3] - p[1]) * 0.12;
            p[4] += (p[5] - p[4]) * 0.06;
            let (px, py, pk) = (p[0], p[1], p[4]);
            let scroll_y = fx::win().and_then(|w| w.scroll_y().ok()).unwrap_or(0.0);
            let t = self.clock + scroll_y * 0.0015;
            let (w, h) = (self.w, self.h);
            let kx = 1.0 / w.max(700.0) * 3.2;
            let ky = 1.0 / h.max(500.0) * 3.2;
            let mode = self.o.mode;
            let nb = (if mode == FieldMode::Ascii { self.o.bands * 0.62 } else { self.o.bands }) / 3.2;
            let pr = self.o.progress.and_then(|s| s.try_get_untracked()).unwrap_or(1.0);
            let burst = !self.blooms.is_empty();
            let l = match mode {
                FieldMode::Ascii => self.cw * 2.1,
                FieldMode::Dots => (if w < 700.0 { 7.0 } else { 8.0 }) * 2.2,
                FieldMode::Dither => 10.0,
            };
            let drain = w / l / (self.blooms.len().max(1) as f64);
            let seed = self.o.seed;
            let sinks: Vec<(f64, f64)> = self.blooms.iter().map(|b| (b.x, b.y)).collect();
            let top_bloom = self.blooms.iter().fold(0.0_f64, |m, b| m.max(b.y));

            let psi = |x: f64, y: f64| -> f64 {
                let wx = x + (y * ky * 2.1 + t * 0.21).sin() * 70.0 + (y * ky * 5.3 - t * 0.13).sin() * 18.0;
                let wy = y + (x * kx * 1.7 - t * 0.17).cos() * 60.0;
                let mut v = (wx * kx * 2.3 + (wy * ky * 1.4 + t * 0.07).sin() * 1.6 + t * 0.05).sin();
                v += (wy * ky * 3.1 - wx * kx * 1.2 + t * 0.09).sin() * 0.75;
                v += ((wx + wy) * kx * 1.1 - t * 0.04).sin() * 0.45;
                v += wy * ky * 1.6;
                if pk > 0.01 {
                    let (dx, dy) = (x - px, y - py);
                    v += pk * 1.4 * (-(dx * dx + dy * dy) / 9000.0).exp();
                }
                v
            };
            let pf = |x: f64, y: f64| -> f64 {
                if !burst {
                    return psi(x, y) * nb;
                }
                let depth = (y / h - 0.25).clamp(0.0, 1.0);
                let wx = x + (y * ky * 1.3 + x * kx * 0.6 + t * 0.32).sin() * 70.0 * depth + (y * ky * 4.2 - t * 0.21).sin() * 12.0 + (x * kx * 3.1 + t * 0.15).sin() * 20.0 * depth;
                let wy = y + (x * kx * 2.2 + t * 0.27).cos() * 12.0;
                let mut v = wx / l + (wy * ky * 4.0 + wx * kx * 1.2 + t * 0.3).sin() * 2.6 * (0.25 + depth) + (wy * ky * 7.5 - wx * kx * 2.0 - t * 0.22).sin() * 0.9 * (0.2 + depth);
                for &(bx, by) in &sinks {
                    v += drain * 1.15 * (wx - bx).atan2(wy - by) / (PI * 2.0);
                }
                if pk > 0.01 {
                    let (dx, dy) = (x - px, y - py);
                    v += pk * 3.0 * (-(dx * dx + dy * dy) / 9000.0).exp();
                }
                v
            };
            let hidden = |x: f64, y: f64| -> bool {
                if !burst {
                    return false;
                }
                let cut = h * (1.04 - pr * 1.45) + (x * 0.05 + t).sin() * 14.0;
                y < cut || y < top_bloom + 4.0
            };
            let region = |x: f64, y: f64| (x * kx * 1.5 + y * ky * 0.9 + t * 0.03 + seed).sin() + (y * ky * 2.0 - x * kx * 0.7 - t * 0.025 + seed * 0.7).cos() * 0.8;
            let color_for = |reg: f64, n: f64| -> usize {
                let hh = ((n * 12.9898 + seed * 78.233).sin() * 43758.5453).abs() % 1.0;
                if reg > 0.85 {
                    return if hh < 0.82 { CREAM } else { TEAL[0] };
                }
                if hh < 0.035 {
                    return RED[0];
                }
                if hh > 0.992 {
                    return MUSTARD;
                }
                let i = ((hh * 3.0) as usize).min(2);
                if reg > 0.15 {
                    TEAL[i]
                } else if reg > -0.7 {
                    GREEN[i]
                } else {
                    RED[i]
                }
            };
            let has_quiet = !self.o.quiet.is_empty();
            let ctx = &self.ctx;
            let _ = ctx.set_transform(self.dpr, 0.0, 0.0, self.dpr, 0.0, 0.0);

            match mode {
                FieldMode::Dither => {
                    let cell = if w < 700.0 { 3.0 } else { 4.0 };
                    let gw = (w / cell).ceil() as u32;
                    let gh = (h / cell).ceil() as u32;
                    if self.off.width() != gw || self.off.height() != gh {
                        self.off.set_width(gw);
                        self.off.set_height(gh);
                    }
                    let len = (gw * gh * 4) as usize;
                    if self.buf.len() != len {
                        self.buf = vec![255; len];
                    }
                    for j in 0..gh {
                        let y = f64::from(j) * cell;
                        for i in 0..gw {
                            let x = f64::from(i) * cell;
                            let k = ((j * gw + i) * 4) as usize;
                            let mut rgb = self.ground;
                            let mut done = false;
                            if burst {
                                match self.bloom_at(x, y, pr) {
                                    Hit::In(c, _) => {
                                        rgb = self.rgb[c];
                                        done = true;
                                    }
                                    Hit::Gap => done = true,
                                    Hit::Out => done = hidden(x, y),
                                }
                            }
                            if !done {
                                let p = pf(x, y);
                                let n = p.floor();
                                let f = p - n;
                                let i1 = 1.0 - (f - 0.5).abs() * 2.0;
                                let q = if has_quiet { self.quiet_at(x, y) } else { 0.0 };
                                let reg = region(x, y);
                                let lum = if q >= 1.0 { 0.0 } else { i1.powf(1.6) * (if reg > 0.85 { 1.0 } else { 0.85 }) * (1.0 - q) };
                                if lum > BAYER[(((j & 3) * 4) + (i & 3)) as usize] {
                                    rgb = self.rgb[color_for(reg, n)];
                                } else if q < 1.0 && ((i + j) & 1) == 0 && lum > 0.12 {
                                    rgb = self.rgb[DIM];
                                }
                            }
                            self.buf[k] = rgb[0];
                            self.buf[k + 1] = rgb[1];
                            self.buf[k + 2] = rgb[2];
                            self.buf[k + 3] = 255;
                        }
                    }
                    if let Ok(img) = web_sys::ImageData::new_with_u8_clamped_array_and_sh(Clamped(&self.buf), gw, gh) {
                        let _ = self.octx.put_image_data(&img, 0.0, 0.0);
                    }
                    ctx.set_image_smoothing_enabled(false);
                    let _ = ctx.draw_image_with_html_canvas_element_and_dw_and_dh(&self.off, 0.0, 0.0, f64::from(gw) * cell, f64::from(gh) * cell);
                }
                FieldMode::Dots => {
                    let pitch = if w < 700.0 { 7.0 } else { 8.0 };
                    ctx.set_fill_style_str(&self.ground_css);
                    ctx.fill_rect(0.0, 0.0, w, h);
                    let paths: Vec<web_sys::Path2d> = (0..self.css.len()).filter_map(|_| web_sys::Path2d::new().ok()).collect();
                    if paths.len() != self.css.len() {
                        return;
                    }
                    let mut y = pitch / 2.0;
                    while y < h {
                        let mut x = pitch / 2.0;
                        while x < w {
                            let mut skip = false;
                            if burst {
                                match self.bloom_at(x, y, pr) {
                                    Hit::In(c, _) => {
                                        let r = pitch * 0.46;
                                        paths[c].move_to(x + r, y);
                                        let _ = paths[c].arc(x, y, r, 0.0, PI * 2.0);
                                        skip = true;
                                    }
                                    Hit::Gap => skip = true,
                                    Hit::Out => skip = hidden(x, y),
                                }
                            }
                            if !skip {
                                let p = pf(x, y);
                                let n = p.floor();
                                let i1 = 1.0 - (p - n - 0.5).abs() * 2.0;
                                let q = if has_quiet { self.quiet_at(x, y) } else { 0.0 };
                                let (c, r) = if i1 > 0.56 && q < 0.6 {
                                    (color_for(region(x, y), n), pitch * (0.26 + 0.18 * ((i1 - 0.56) / 0.3).min(1.0)) * (1.0 - q * 0.6))
                                } else {
                                    (DIM, pitch * 0.26)
                                };
                                paths[c].move_to(x + r, y);
                                let _ = paths[c].arc(x, y, r, 0.0, PI * 2.0);
                            }
                            x += pitch;
                        }
                        y += pitch;
                    }
                    for (c, path) in paths.iter().enumerate() {
                        ctx.set_fill_style_str(&self.css[c]);
                        ctx.fill_with_path_2d(path);
                    }
                }
                FieldMode::Ascii => {
                    ctx.set_fill_style_str(&self.ground_css);
                    ctx.fill_rect(0.0, 0.0, w, h);
                    let (cw, ch, d) = (self.cw, self.ch, self.dpr);
                    let blink = (t * 2.0).floor();
                    let glyph = |g: usize, c: usize, x: f64, y: f64| {
                        let _ = ctx.draw_image_with_html_canvas_element_and_sw_and_sh_and_dx_and_dy_and_dw_and_dh(&self.atlas, g as f64 * cw * d, c as f64 * ch * d, cw * d, ch * d, x, y, cw, ch);
                    };
                    let mut y = 0.0;
                    while y < h {
                        let mut x = 0.0;
                        while x < w {
                            let (cx, cy) = (x + cw / 2.0, y + ch / 2.0);
                            let q = if has_quiet { self.quiet_at(cx, cy) } else { 0.0 };
                            x += cw;
                            if q >= 1.0 {
                                continue;
                            }
                            let (x, y) = (x - cw, y);
                            if burst {
                                match self.bloom_at(cx, cy, pr) {
                                    Hit::In(c, ring) => {
                                        glyph([14, 15, 13][((ring / 2) % 3) as usize], c, x, y);
                                        continue;
                                    }
                                    Hit::Gap => continue,
                                    Hit::Out => {
                                        if hidden(cx, cy) {
                                            continue;
                                        }
                                    }
                                }
                            }
                            let p0 = pf(cx, cy);
                            let n = p0.floor();
                            let i1 = (1.0 - (p0 - n - 0.5).abs() * 2.0) * (1.0 - q);
                            let mut col = DIM;
                            let mut g: usize;
                            if i1 > 0.55 {
                                let gx = pf(cx + 2.0, cy) - p0;
                                let gy = pf(cx, cy + 2.0) - p0;
                                let a = gx.atan2(-gy);
                                let o = ((a % PI) + PI) % PI;
                                g = if !(PI / 8.0..=PI * 7.0 / 8.0).contains(&o) { 4 } else if o < PI * 3.0 / 8.0 { 9 } else if o < PI * 5.0 / 8.0 { 8 } else { 7 };
                                let reg = region(cx, cy);
                                col = color_for(reg, n);
                                if col == CREAM && i1 > 0.8 && g == 4 {
                                    g = 5;
                                }
                                let hh = ((x * 3.1 + y * 7.7) * 0.37 + blink * 1.3).sin().abs() % 1.0;
                                if reg > 0.85 && hh > 0.988 {
                                    g = 11;
                                    col = RED[0];
                                }
                            } else if i1 > 0.38 {
                                g = 2;
                            } else {
                                continue;
                            }
                            glyph(g, col, x, y);
                        }
                        y += ch;
                    }
                }
            }
        }
    }

    type Loop = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;

    fn kick(e: &Rc<RefCell<Eng>>, lp: &Loop) {
        let Ok(mut s) = e.try_borrow_mut() else { return };
        if s.raf.is_some() {
            return;
        }
        if let (Some(w), Some(cb)) = (fx::win(), lp.borrow().as_ref()) {
            s.raf = w.request_animation_frame(cb.as_ref().unchecked_ref()).ok();
        }
    }

    /// Starts the field on `cv`; the returned guard stops it.
    pub fn start(cv: Cv, o: Opts) -> fx::Guard {
        let mut g = fx::Guard::default();
        let Some(ctx) = cv.get_context("2d").ok().flatten().and_then(|c| c.dyn_into::<Ctx>().ok()) else { return g };
        let (Some((off, octx)), Some((atlas, actx))) = (canvas(), canvas()) else { return g };
        let p = palette(&o.palette).canvas.clone_ref();
        let css: Vec<String> = [p.bright, p.bands[2], p.bands[4], p.bands[0], p.bands[1], p.bands[3], p.bands[0], p.streak[0], p.streak[2], p.bands[1], p.streak[3], p.dim]
            .iter()
            .map(|s| (*s).to_string())
            .collect();
        let rgb = css.iter().map(|c| hex(c)).collect();
        let host = cv.parent_element();
        let eng = Rc::new(RefCell::new(Eng {
            o,
            cv,
            ctx,
            off,
            octx,
            atlas,
            actx,
            w: 1.0,
            h: 1.0,
            dpr: 1.0,
            cw: 8.0,
            ch: 14.0,
            clock: 0.0,
            last: 0.0,
            visible: false,
            still: fx::reduced(),
            ptr: [-9999.0, -9999.0, -9999.0, -9999.0, 0.0, 0.0],
            css,
            rgb,
            ground: hex(p.ground),
            ground_css: p.ground.to_string(),
            blooms: Vec::new(),
            buf: Vec::new(),
            raf: None,
        }));
        if let Ok(mut s) = eng.try_borrow_mut() {
            s.clock = s.o.seed * 37.1;
            s.size();
        }
        let lp: Loop = Rc::new(RefCell::new(None));
        let alive = Rc::new(Cell::new(true));
        {
            let (e, lp2, alive) = (eng.clone(), lp.clone(), alive.clone());
            *lp.borrow_mut() = Some(Closure::new(move |now: f64| {
                let again = {
                    let Ok(mut s) = e.try_borrow_mut() else { return };
                    s.raf = None;
                    if !alive.get() {
                        return;
                    }
                    s.draw(now);
                    s.visible && !s.still
                };
                if again {
                    kick(&e, &lp2);
                }
            }));
        }
        kick(&eng, &lp);

        // visibility and scroll: draw while on screen, pause off it
        {
            let (e, lp) = (eng.clone(), lp.clone());
            fx::on_scroll_frame(
                move || {
                    let vis = {
                        let Ok(mut s) = e.try_borrow_mut() else { return };
                        let r = s.cv.get_bounding_client_rect();
                        let ih = fx::inner_h();
                        let vis = r.bottom() > 0.0 && r.top() < ih;
                        if vis && !s.visible {
                            s.last = 0.0;
                        }
                        s.visible = vis;
                        let (cw, ch) = (r.width().round(), r.height().round());
                        if (cw - s.w).abs() > 0.5 || (ch - s.h).abs() > 0.5 {
                            s.size();
                        }
                        vis
                    };
                    if vis {
                        kick(&e, &lp);
                    }
                },
                &mut g,
            );
        }
        // the pointer vortex
        if let Some(host) = host {
            let t: web_sys::EventTarget = host.into();
            let e = eng.clone();
            fx::listen(&t, "pointermove", move |ev| {
                let Some(m) = ev.dyn_ref::<web_sys::MouseEvent>() else { return };
                let Ok(mut s) = e.try_borrow_mut() else { return };
                let r = s.cv.get_bounding_client_rect();
                s.ptr[2] = f64::from(m.client_x()) - r.left();
                s.ptr[3] = f64::from(m.client_y()) - r.top();
                if s.ptr[0] < -999.0 {
                    s.ptr[0] = s.ptr[2];
                    s.ptr[1] = s.ptr[3];
                }
                s.ptr[5] = 1.0;
            }, &mut g);
            let e = eng.clone();
            fx::listen(&t, "pointerleave", move |_| {
                if let Ok(mut s) = e.try_borrow_mut() {
                    s.ptr[5] = 0.0;
                }
            }, &mut g);
        }
        // once the mono face is in, redraw the ascii atlas with it
        {
            let (e, lp, alive) = (eng.clone(), lp.clone(), alive.clone());
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(ready) = fx::doc()
                    .and_then(|d| js_sys::Reflect::get(&d, &JsValue::from_str("fonts")).ok())
                    .and_then(|f| js_sys::Reflect::get(&f, &JsValue::from_str("ready")).ok())
                    .and_then(|r| r.dyn_into::<js_sys::Promise>().ok())
                {
                    let _ = wasm_bindgen_futures::JsFuture::from(ready).await;
                }
                if alive.get() {
                    if let Ok(mut s) = e.try_borrow_mut() {
                        s.size();
                    }
                    kick(&e, &lp);
                }
            });
        }
        g.add(move || {
            alive.set(false);
            if let Ok(mut s) = eng.try_borrow_mut() {
                if let (Some(id), Some(w)) = (s.raf.take(), fx::win()) {
                    let _ = w.cancel_animation_frame(id);
                }
                s.buf = Vec::new();
                s.blooms.clear();
            }
            // nothing is queued now, so the frame closure can go
            lp.borrow_mut().take();
        });
        g
    }

    trait CloneRef {
        fn clone_ref(&self) -> Pal;
    }
    pub struct Pal {
        ground: &'static str,
        dim: &'static str,
        bands: [&'static str; 5],
        bright: &'static str,
        streak: [&'static str; 4],
    }
    impl CloneRef for super::super::theme::Canvas {
        fn clone_ref(&self) -> Pal {
            Pal { ground: self.ground, dim: self.dim, bands: self.bands, bright: self.bright, streak: self.streak }
        }
    }
}
