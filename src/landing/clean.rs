//! The clean landing: the workspace look (grey ground, white cards, coral,
//! Inter) with ASCII as the base. A drifting field behind the hero; 00 and 01
//! pinned while the scroll types the topic and draws the map of questions;
//! two tiles and the prices slide in; a closing band, the name rising letter
//! by letter, and the footer. Styles in /landing.css under `.lc`.

use leptos::prelude::*;

use super::{ascii, PLANS};

#[component]
pub fn CleanLanding(enter: &'static str) -> impl IntoView {
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let g = engine::start();
        super::fx::keep(g);
    });

    view! {
        // Plain links in the body: they load with the landing and leave with it
        <link rel="stylesheet" href="/landing.css?v=dark2"/>
        <link rel="preconnect" href="https://fonts.googleapis.com"/>
        <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin=""/>
        <link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700&family=JetBrains+Mono:wght@400;500;600&display=swap"/>
        <div class="lc">
            <div class="lc-top" aria-hidden="true"><i></i><span class="lc-mono">"0%"</span></div>
            <section class="lc-hero">
                <canvas class="lc-field" data-field="hero" aria-hidden="true"></canvas>
                <header class="lc-nav">
                    <a class="lc-brand" href="/">"monoask"<i>"."</i></a>
                    <nav class="lc-links" aria-label="Sekcje">
                        <a href="#jak">"Jak to wygląda"</a>
                        <a href="#mapa">"Mapa pytań"</a>
                        <a href="#cennik">"Cennik"</a>
                    </nav>
                    <div class="lc-navr">
                        <crate::app::ThemeToggle/>
                        <a class="lc-login" href=enter>"Zaloguj"</a>
                        <a class="lc-btn lc-btn--p" href=enter>"Zacznij za darmo"</a>
                    </div>
                </header>
                <div class="lc-hero__copy">
                    <span class="lc-k lc-mono">"BADANIE PYTAŃ I SERP · 62 RYNKI"</span>
                    <h1>"O co pytają,"<br/><em>"zanim kupią?"</em></h1>
                    <p class="lc-lead">"Wpisz temat. Dostajesz pytania, które ludzie zadają wyszukiwarce, z wolumenem, i to, kto dziś trzyma dla nich wyniki."</p>
                    <Ask id="lc-q1" enter=enter/>
                    <span class="lc-note">"3 wyszukania dziennie za darmo, bez karty"</span>
                </div>
                <a class="lc-cue" href="#jak" aria-label="Przewiń do: jak to wygląda">
                    <span class="lc-cue__mouse" aria-hidden="true"><i></i></span>
                    <span class="lc-cue__t lc-mono" aria-hidden="true">"przewiń"</span>
                </a>
            </section>

            <canvas class="lc-div" data-field="divider" aria-hidden="true"></canvas>

            <section class="lc-sec lc-pinned" id="jak" style="height:280vh">
                <div class="lc-pin">
                    <Head k="00 / JAK TO WYGLĄDA" h="Temat na wejściu, plan na wyjściu." p="Wpisz temat, a w kilka sekund dostajesz pytania z wolumenem, posortowane po tym, ile osób je zadaje."/>
                    <pre class="lc-ascii" id="lc-a00" aria-label="Okno aplikacji: wpisany temat i lista pytań z wolumenem" inner_html=ascii::app(0.0, 104, 0.0)></pre>
                    <div class="lc-prog" data-for="jak"><i></i></div>
                </div>
            </section>

            <canvas class="lc-div" data-field="divider" aria-hidden="true"></canvas>

            <section class="lc-sec lc-pinned" id="mapa" style="height:320vh">
                <div class="lc-pin">
                    <Head k="01 / MAPA PYTAŃ" h="Jeden temat. Setki pytań." p="Pytajniki, które ludzie doklejają do hasła, rozpisane na prawdziwe zapytania. Każde z miesięcznym wolumenem."/>
                    <pre class="lc-ascii lc-ascii--map" id="lc-a01" aria-label="Mapa pytań dla tematu ekspres do kawy" inner_html=ascii::map(0.0, 148)></pre>
                    <pre class="lc-ascii lc-ascii--map lc-steps" id="lc-a01s" inner_html=ascii::steps(0.0, 148)></pre>
                </div>
            </section>

            <canvas class="lc-div" data-field="divider" aria-hidden="true"></canvas>

            <section class="lc-sec">
                <div class="lc-sh" data-reveal=""><div class="lc-sh__l"><span class="lc-k lc-mono">"02 / DALEJ"</span><h2>"Pierwsza strona i plan tekstów"</h2></div></div>
                <div class="lc-row2">
                    <div class="lc-tile" data-reveal="">
                        <canvas data-field="serp" aria-hidden="true"></canvas>
                        <div class="lc-tile__t"><b>"Pierwsza strona"</b><span>"Kto trzyma top 10, czy jest snippet i blok pytań, jak trudno tam wejść."</span></div>
                    </div>
                    <div class="lc-tile" data-reveal="">
                        <canvas data-field="cluster" aria-hidden="true"></canvas>
                        <div class="lc-tile__t"><b>"Plan tekstów"</b><span>"Pytania zbite w tematy. Jeden temat to jeden tekst, z briefem do napisania."</span></div>
                    </div>
                </div>
            </section>

            <canvas class="lc-div" data-field="divider" aria-hidden="true"></canvas>

            <section class="lc-sec" id="cennik">
                <div class="lc-sh" data-reveal=""><div class="lc-sh__l"><span class="lc-k lc-mono">"03 / CENNIK"</span><h2>"Płać za tematy, nie za słowa"</h2></div></div>
                <div class="lc-price">
                    {PLANS.iter().map(|p| view! {
                        <div class="lc-pc" data-reveal="" data-on=p.hot.then_some("")>
                            <span class="lc-k lc-mono">{p.name.to_uppercase()}</span>
                            <span class="lc-pc__p">{format!("{} zł", p.price)}<small>{format!(" {}", if p.price == "0" { p.note.to_string() } else { format!("{}, {}", p.per.trim_start_matches("zł ").trim(), p.note) })}</small></span>
                            <ul>{p.items.iter().map(|i| view! { <li>{*i}</li> }).collect_view()}</ul>
                            <a class=if p.hot { "lc-btn lc-btn--p" } else { "lc-btn" } href=enter>{p.cta}</a>
                        </div>
                    }).collect_view()}
                </div>
            </section>

            <section class="lc-fin">
                <div class="lc-fin__in" data-reveal="">
                    <h2>"Twój temat ma już swoje pytania."<br/><em>"Sprawdź które."</em></h2>
                    <Ask id="lc-q2" enter=enter/>
                </div>
                <canvas class="lc-band" data-field="band" aria-hidden="true"></canvas>
                <div class="lc-word" aria-hidden="true">
                    {"monoask".chars().map(|c| view! { <span>{c.to_string()}</span> }).collect_view()}
                </div>
                <footer class="lc-foot">
                    <a class="lc-brand" href="/">"monoask"<i>"."</i></a>
                    <span class="lc-foot__links"><a href="#jak">"Jak to wygląda"</a><a href="#mapa">"Mapa pytań"</a><a href="#cennik">"Cennik"</a><a href=enter>"Pulpit"</a></span>
                    <span class="lc-k lc-mono">"© 2026 MONOASK"</span>
                </footer>
            </section>
        </div>
    }
}

/// A faint, slowly drifting ASCII field behind a page of the workspace
/// (the projects page). Fixed to the window, under the content, no pointer.
#[component]
pub fn AsciiBackdrop() -> impl IntoView {
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let g = engine::start();
        super::fx::keep(g);
    });
    view! {
        <link rel="stylesheet" href="/landing.css?v=dark2"/>
        <div class="lc lc-backdrop" aria-hidden="true"><canvas data-field="backdrop"></canvas></div>
    }
}

#[component]
fn Head(k: &'static str, h: &'static str, p: &'static str) -> impl IntoView {
    view! {
        <div class="lc-sh">
            <div class="lc-sh__l"><span class="lc-k lc-mono">{k}</span><h2>{h}</h2></div>
            <p>{p}</p>
        </div>
    }
}

/// The search line. Searching needs an account, so it leads in with the topic.
#[component]
fn Ask(id: &'static str, enter: &'static str) -> impl IntoView {
    view! {
        <form class="lc-ask" role="search" action=enter method="get">
            <label class="lc-ask__mk lc-mono">
                <span class="lc-sr">"Rynek"</span>
                <select name="market">
                    <option value="pl-pl">"PL · polski"</option>
                    <option value="de-de">"DE · deutsch"</option>
                    <option value="en-gb">"UK · english"</option>
                    <option value="en-us">"US · english"</option>
                </select>
            </label>
            <label class="lc-ask__in" for=id>
                <span class="lc-sr">"Temat"</span>
                <input id=id name="q" placeholder="np. ekspres do kawy" autocomplete="off"/>
            </label>
            <button class="lc-btn lc-btn--p" type="submit">"Szukaj →"</button>
        </form>
    }
}

#[cfg(feature = "hydrate")]
mod engine {
    //! The motion: canvases on one frame loop (only those on screen), the
    //! pinned sections and the closing word on the scroll.

    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;
    use web_sys::{CanvasRenderingContext2d as Ctx, Element, HtmlCanvasElement, HtmlElement};

    use super::super::{ascii, fx};

    #[derive(Clone, Copy, PartialEq)]
    enum Kind {
        Hero,
        Serp,
        Cluster,
        Band,
        Divider,
        Backdrop,
    }

    struct Cv {
        el: HtmlCanvasElement,
        ctx: Ctx,
        w: f64,
        h: f64,
        kind: Kind,
    }

    const CORAL: &str = "#ff5a3c";

    // Canvas colours follow the page theme (`data-theme` on <html>), read
    // each frame so the switch takes effect without a reload.
    thread_local! {
        static DARK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    fn dark() -> bool {
        DARK.with(|d| d.get())
    }
    fn read_theme() {
        let on = fx::win()
            .and_then(|w| w.document())
            .and_then(|d| d.document_element())
            .is_some_and(|e| e.get_attribute("data-theme").as_deref() == Some("dark"));
        DARK.with(|d| d.set(on));
    }
    #[allow(non_snake_case)]
    fn GREY() -> [&'static str; 4] {
        if dark() { ["#3a3a3d", "#4a4a4e", "#5e5e62", "#76767b"] } else { ["#dcdcd9", "#c8c8c5", "#b2b2ae", "#9a9a9f"] }
    }
    #[allow(non_snake_case)]
    fn INK() -> &'static str {
        if dark() { "#ededee" } else { "#1d1d1f" }
    }
    /// Light grey, mid grey, label grey, quiet bar grey.
    fn tone(k: usize) -> &'static str {
        let (l, d) = match k {
            0 => ("#9a9a9f", "#76767b"),
            1 => ("#b2b2ae", "#5e5e62"),
            2 => ("#d6d6d3", "#3a3a3d"),
            _ => ("#6b6b70", "#a1a1a6"),
        };
        if dark() { d } else { l }
    }

    fn size(c: &mut Cv) {
        let r = c.el.get_bounding_client_rect();
        let d = fx::win().map_or(1.0, |w| w.device_pixel_ratio()).min(2.0);
        c.el.set_width((r.width() * d).max(1.0) as u32);
        c.el.set_height((r.height() * d).max(1.0) as u32);
        c.w = r.width();
        c.h = r.height();
        let _ = c.ctx.set_transform(d, 0.0, 0.0, d, 0.0, 0.0);
    }

    fn fract(x: f64) -> f64 {
        x - x.floor()
    }

    fn text(x: &Ctx, s: &str, px: f64, py: f64) {
        let _ = x.fill_text(s, px, py);
    }

    fn hero(c: &Cv, t: f64, narrow: bool) {
        let (x, w, h) = (&c.ctx, c.w, c.h);
        let cs = 12.0;
        let cw = cs * 0.62;
        x.set_font("12px 'JetBrains Mono', ui-monospace, monospace");
        x.set_text_baseline("top");
        let ramp: Vec<char> = " .·:-=+/\\|".chars().collect();
        let cols = (w / cw).ceil() as i32;
        let rows = (h / cs).ceil() as i32;
        let cx = if narrow { 0.5 } else { 0.72 };
        let cy = if narrow { 0.85 } else { 0.55 };
        let mut buf = [0u8; 4];
        for j in 0..rows {
            for i in 0..cols {
                let u = i as f64 / cols as f64;
                let v = j as f64 / rows as f64;
                let f = (u * 9.0 + t * 0.6).sin() + (v * 7.0 - t * 0.45).cos() + ((u + v) * 6.0 + t * 0.3 + (u * 3.0 - t * 0.2).sin()).sin();
                let dist = ((u - cx) * 1.6).hypot(v - cy);
                let a = (f + 3.0) / 6.0 * (1.15 - dist * 0.9).max(0.0);
                if a < 0.22 {
                    continue;
                }
                let k = ((a * ramp.len() as f64) as usize).min(ramp.len() - 1);
                let n = fract(((i as f64) * 12.9898 + (j as f64) * 78.233).sin() * 43758.5453);
                let (ch, col) = if a > 0.62 && n < 0.025 + 0.02 * (t + i as f64 * 0.1).sin() {
                    ('?', CORAL)
                } else {
                    (ramp[k], GREY()[((a * 4.0) as usize).min(3)])
                };
                x.set_fill_style_str(col);
                text(x, ch.encode_utf8(&mut buf), i as f64 * cw, j as f64 * cs);
            }
        }
    }

    fn serp(c: &Cv, t: f64) {
        let (x, w, h) = (&c.ctx, c.w, c.h);
        x.set_font("11px 'JetBrains Mono', ui-monospace, monospace");
        x.set_text_baseline("middle");
        let rh = (h - 20.0) / 10.0;
        for r in 0..10 {
            let y = 10.0 + rh * r as f64 + rh / 2.0;
            x.set_fill_style_str(tone(0));
            text(x, &format!("{:>2}", r + 1), 12.0, y);
            let full = (t * 0.5 - r as f64 * 0.12).clamp(0.0, 1.0);
            let share = 0.35 + 0.6 * ((r * 37 % 10) as f64 / 10.0);
            let len = ((w - 90.0) / 7.0 * share * full).max(0.0) as usize;
            x.set_fill_style_str(if r == 0 { CORAL } else if r < 3 { tone(1) } else { tone(2) });
            text(x, &(if r == 0 { "▇" } else { "▆" }).repeat(len), 36.0, y);
            if r == 0 && full > 0.9 {
                x.set_fill_style_str(CORAL);
                text(x, "snippet", w - 62.0, y);
            }
        }
    }

    fn cluster(c: &Cv, q: f64) {
        let (x, w, h) = (&c.ctx, c.w, c.h);
        x.set_font("11px 'JetBrains Mono', ui-monospace, monospace");
        x.set_text_baseline("middle");
        let centers = [(w * 0.22, h * 0.45, "odkamienianie"), (w * 0.55, h * 0.4, "wybór"), (w * 0.82, h * 0.55, "ceny")];
        let p = q;
        for k in 0..90usize {
            let (ccx, ccy, _) = centers[k % 3];
            let r1 = (k as f64 * 91.7).sin() * 0.5 + 0.5;
            let r2 = (k as f64 * 13.3).sin() * 0.5 + 0.5;
            let (sx, sy) = (r1 * w, r2 * h);
            let a = k as f64 * 2.4;
            let rad = 16.0 + (k % 9) as f64 * 4.0;
            let (tx, ty) = (ccx + a.cos() * rad, ccy + a.sin() * rad * 0.7);
            x.set_fill_style_str(if k % 3 == 1 && p > 0.6 { CORAL } else { tone(1) });
            text(x, if p > 0.6 { "?" } else { "·" }, sx + (tx - sx) * p, sy + (ty - sy) * p);
        }
        if p > 0.8 {
            x.set_fill_style_str(tone(3));
            for (ccx, ccy, name) in centers {
                text(x, name, ccx - name.chars().count() as f64 * 3.3, ccy + 40.0);
            }
        }
    }

    fn band(c: &Cv, t: f64) {
        let (x, w, h) = (&c.ctx, c.w, c.h);
        let cs = 10.0;
        let cw = cs * 0.62;
        x.set_font("10px 'JetBrains Mono', ui-monospace, monospace");
        x.set_text_baseline("top");
        let ramp: Vec<char> = " .·:-=+*".chars().collect();
        let cols = (w / cw).ceil() as i32;
        let rows = (h / cs).ceil() as i32;
        let mut buf = [0u8; 4];
        for j in 0..rows {
            for i in 0..cols {
                let u = i as f64 / cols as f64;
                let v = j as f64 / rows as f64;
                let warp = (u * 7.0 + t * 0.8).sin() * 0.9 + (v * 5.0 - t * 0.5 + u * 3.0).sin() * 0.6;
                let f = ((v * 18.0 + warp * 3.0) + (u * 4.0 - t).sin() * 2.0).sin();
                let a = (f + 1.0) / 2.0;
                if a < 0.35 {
                    continue;
                }
                let ch = ramp[((a * ramp.len() as f64) as usize).min(ramp.len() - 1)];
                let coral = (-(((u - 0.22) / 0.2).powi(2) + ((v - 0.7) / 0.35).powi(2))).exp() * (0.6 + 0.4 * (t * 0.3).sin());
                let ink = (-(((u - 0.78) / 0.16).powi(2) + ((v - 0.45) / 0.4).powi(2))).exp();
                let col = if coral > 0.45 && a > 0.55 {
                    CORAL
                } else if ink > 0.5 && a > 0.6 {
                    INK()
                } else {
                    GREY()[((a * 3.2) as usize).min(3)]
                };
                x.set_fill_style_str(col);
                text(x, ch.encode_utf8(&mut buf), i as f64 * cw, j as f64 * cs);
            }
        }
    }

    /// Between sections: a lens of the hero's field. It opens from the
    /// middle as it comes into view and closes as it leaves; the glyphs flow
    /// with time and the scroll, with the odd orange question mark
    fn divider(c: &Cv, pass: f64, t: f64) {
        let (x, w, h) = (&c.ctx, c.w, c.h);
        let cs = 11.0;
        let cw = cs * 0.62;
        x.set_font("11px 'JetBrains Mono', ui-monospace, monospace");
        x.set_text_baseline("top");
        let ramp: Vec<char> = " .·:-=+/\\|".chars().collect();
        let cols = (w / cw).ceil() as i32;
        let rows = (h / cs).ceil() as i32;
        let open = 1.0 - (1.0 - (pass / 0.45).clamp(0.0, 1.0)).powi(3);
        let close = ((1.0 - pass) / 0.25).clamp(0.0, 1.0);
        let size = open * close;
        if size <= 0.01 {
            return;
        }
        // the lens: wide and low, drifting a little sideways with the pass
        let (cx, rx, ry) = (0.5 + (pass - 0.5) * 0.12, 0.62 * size, 0.62 * size.sqrt());
        let mut buf = [0u8; 4];
        for j in 0..rows {
            for i in 0..cols {
                let u = i as f64 / cols as f64;
                let v = j as f64 / rows as f64;
                let lens = 1.0 - (((u - cx) / rx).powi(2) + ((v - 0.5) / ry).powi(2)).sqrt();
                if lens <= 0.0 {
                    continue;
                }
                let f = (u * 11.0 + t * 0.6).sin() + (v * 5.0 - t * 0.45).cos() + ((u * 1.6 + v) * 6.0 + t * 0.3 + (u * 4.0 - t * 0.2).sin()).sin();
                let a = (f + 3.0) / 6.0 * (lens * 1.6).min(1.0);
                if a < 0.2 {
                    continue;
                }
                let k = ((a * ramp.len() as f64) as usize).min(ramp.len() - 1);
                let n = fract(((i as f64) * 12.9898 + (j as f64) * 78.233 + 3.1).sin() * 43758.5453);
                let (ch, col) = if a > 0.55 && n < 0.02 + 0.015 * (t * 1.3 + i as f64 * 0.2).sin() {
                    ('?', CORAL)
                } else {
                    (ramp[k], GREY()[((a * 4.0) as usize).min(3)])
                };
                x.set_fill_style_str(col);
                text(x, ch.encode_utf8(&mut buf), i as f64 * cw, j as f64 * cs);
            }
        }
    }

    /// The hero's field, quieter: lighter glyphs, fewer of them, a slow
    /// drift, and a question mark now and then
    fn backdrop(c: &Cv, t: f64) {
        let (x, w, h) = (&c.ctx, c.w, c.h);
        let cs = 12.0;
        let cw = cs * 0.62;
        x.set_font("12px 'JetBrains Mono', ui-monospace, monospace");
        x.set_text_baseline("top");
        let ramp: Vec<char> = " .·:-=+/\\|".chars().collect();
        let light = if dark() { ["#262628", "#2c2c2f", "#333336", "#3b3b3e"] } else { ["#e6e6e3", "#dddddb", "#d3d3d0", "#c6c6c3"] };
        let cols = (w / cw).ceil() as i32;
        let rows = (h / cs).ceil() as i32;
        let mut buf = [0u8; 4];
        for j in 0..rows {
            for i in 0..cols {
                let u = i as f64 / cols as f64;
                let v = j as f64 / rows as f64;
                let f = (u * 7.0 + t * 0.6).sin() + (v * 6.0 - t * 0.45).cos() + ((u + v) * 5.0 + t * 0.3 + (u * 3.0 - t * 0.2).sin()).sin();
                // two soft pools, bottom right and top left, the middle left calm
                let pool = (-(((u - 0.88) / 0.35).powi(2) + ((v - 0.85) / 0.45).powi(2))).exp()
                    + 0.7 * (-(((u - 0.05) / 0.25).powi(2) + ((v - 0.1) / 0.3).powi(2))).exp();
                let a = (f + 3.0) / 6.0 * pool.min(1.0);
                if a < 0.2 {
                    continue;
                }
                let k = ((a * ramp.len() as f64) as usize).min(ramp.len() - 1);
                let n = fract(((i as f64) * 12.9898 + (j as f64) * 78.233 + 7.7).sin() * 43758.5453);
                let (ch, col) = if a > 0.5 && n < 0.012 + 0.01 * (t + i as f64 * 0.1).sin() {
                    ('?', if dark() { "#7a3527" } else { "#ffb3a3" })
                } else {
                    (ramp[k], light[((a * 4.0) as usize).min(3)])
                };
                x.set_fill_style_str(col);
                text(x, ch.encode_utf8(&mut buf), i as f64 * cw, j as f64 * cs);
            }
        }
    }

    fn scroll_y() -> f64 {
        fx::win().and_then(|w| w.scroll_y().ok()).unwrap_or(0.0)
    }

    fn draw(c: &Cv, now: f64) {
        let r = c.el.get_bounding_client_rect();
        let ih = fx::inner_h();
        if r.bottom() < 0.0 || r.top() > ih {
            return;
        }
        c.ctx.clear_rect(0.0, 0.0, c.w, c.h);
        read_theme();
        let t = now / 1000.0;
        // how far a tile has come into view: 0 at the bottom edge, 1 well inside
        let q = ((ih - r.top()) / (ih * 0.7)).clamp(0.0, 1.0);
        match c.kind {
            Kind::Hero => hero(c, t + scroll_y() * 0.002, c.w < 700.0),
            Kind::Serp => serp(c, q * 4.0),
            Kind::Cluster => cluster(c, q),
            Kind::Band => band(c, t * 0.5 + scroll_y() * 0.004),
            Kind::Backdrop => backdrop(c, t * 0.5),
            Kind::Divider => {
                // 0 as it enters at the bottom, 1 as it leaves at the top
                let pass = ((ih - r.top()) / (ih + r.height())).clamp(0.0, 1.0);
                divider(c, pass, t + scroll_y() * 0.003);
            }
        }
    }

    /// Columns a <pre> holds at its own font size (the mono advance is 0.6em)
    fn cols(el: &Element) -> usize {
        let fs = fx::win()
            .and_then(|w| w.get_computed_style(el).ok().flatten())
            .and_then(|s| s.get_property_value("font-size").ok())
            .and_then(|v| v.trim_end_matches("px").parse::<f64>().ok())
            .unwrap_or(12.5);
        (el.client_width() as f64 / (fs * 0.6)).floor().max(20.0) as usize
    }

    /// Eased positions of the scroll-driven parts, chasing where the scroll is
    #[derive(Default)]
    struct Follow {
        page: Option<f64>,
        /// When the page last moved, for hiding the percentage once it rests
        moved: f64,
        p00: Option<f64>,
        p01: Option<f64>,
        word: Option<f64>,
        last: f64,
    }

    /// Where the scroll puts each part right now
    fn targets(d: &web_sys::Document) -> (Option<f64>, Option<f64>, Option<f64>) {
        let p00 = d.get_element_by_id("jak").map(|s| fx::progress(&s));
        let p01 = d.get_element_by_id("mapa").map(|s| fx::progress(&s));
        let total = d.document_element().map_or(0.0, |e| e.scroll_height() as f64);
        let word = Some(((scroll_y() + fx::inner_h() - (total - 650.0)) / 560.0).clamp(0.0, 1.0));
        (p00, p01, word)
    }

    fn near(el: &Element) -> bool {
        let r = el.get_bounding_client_rect();
        r.bottom() > -200.0 && r.top() < fx::inner_h() + 200.0
    }

    thread_local! {
        /// The last HTML written to each text block, so an unchanged frame
        /// leaves the DOM alone
        static LAST: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
    }

    fn set_html(el: &Element, html: String) {
        let id = el.id();
        let same = LAST.with(|l| l.borrow().iter().any(|(k, v)| *k == id && *v == html));
        if same {
            return;
        }
        el.set_inner_html(&html);
        LAST.with(|l| {
            let mut l = l.borrow_mut();
            match l.iter_mut().find(|(k, _)| *k == id) {
                Some(slot) => slot.1 = html,
                None => l.push((id, html)),
            }
        });
    }

    /// Draws the text sections and the closing word at the given positions
    fn paint(d: &web_sys::Document, p00: f64, p01: f64, word: f64, clock: f64) {
        if let (Some(sec), Some(pre)) = (d.get_element_by_id("jak"), d.get_element_by_id("lc-a00")) {
            if near(&sec) {
                set_html(&pre, ascii::app(p00 * ascii::APP_END, cols(&pre).min(104), clock));
                if let Some(bar) = sec.query_selector(".lc-prog i").ok().flatten().and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
                    let _ = bar.style().set_property("transform", &format!("scaleX({p00:.4})"));
                }
            }
        }
        if let (Some(sec), Some(pre), Some(st)) = (d.get_element_by_id("mapa"), d.get_element_by_id("lc-a01"), d.get_element_by_id("lc-a01s")) {
            if near(&sec) {
                let t = p01 * ascii::MAP_END;
                let n = cols(&pre);
                set_html(&pre, ascii::map(t, n));
                set_html(&st, ascii::steps(t, n));
            }
        }
        if let Some(w) = d.query_selector(".lc-word").ok().flatten() {
            if near(&w) {
                if let Ok(spans) = w.query_selector_all("span") {
                    for i in 0..spans.length() {
                        if let Some(el) = spans.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                            fx::set_var(&el, "--v", (word * 1.4 - i as f64 * 0.066).clamp(0.0, 1.0));
                        }
                    }
                }
            }
        }
    }

    /// The orange line along the top edge and its percentage, which shows
    /// while the page moves and fades once it rests
    fn top_line(d: &web_sys::Document, p: f64, moving: bool) {
        let Some(bar) = d.query_selector(".lc-top").ok().flatten() else { return };
        if let Some(i) = bar.query_selector("i").ok().flatten().and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
            let _ = i.style().set_property("transform", &format!("scaleX({p:.4})"));
        }
        if let Some(l) = bar.query_selector("span").ok().flatten().and_then(|e| e.dyn_into::<HtmlElement>().ok()) {
            let pct = format!("{}%", (p * 100.0).round() as i64);
            if l.text_content().as_deref() != Some(pct.as_str()) {
                l.set_text_content(Some(&pct));
            }
            let _ = l.style().set_property("left", &format!("{:.3}%", p * 100.0));
            if moving && p > 0.005 {
                let _ = bar.set_attribute("data-moving", "");
            } else {
                let _ = bar.remove_attribute("data-moving");
            }
        }
    }

    /// The scroll cue dissolves as soon as the page moves, and comes back at the top
    fn cue(d: &web_sys::Document) {
        let Some(c) = d.query_selector(".lc-cue").ok().flatten() else { return };
        if scroll_y() > 24.0 {
            let _ = c.set_attribute("data-gone", "");
        } else {
            let _ = c.remove_attribute("data-gone");
        }
    }

    /// One frame of the follow: move each part a share of the way to its
    /// target, the share set by elapsed time so the feel holds at any frame rate
    fn follow(f: &mut Follow, now: f64) {
        let Some(d) = fx::doc() else { return };
        let dt = if f.last == 0.0 { 16.0 } else { (now - f.last).clamp(0.0, 64.0) };
        f.last = now;
        let k = 1.0 - (-dt / 1000.0 * 7.0).exp();
        let (a, b, c) = targets(&d);
        let ease = |cur: &mut Option<f64>, to: Option<f64>| {
            if let Some(to) = to {
                let v = cur.map_or(to, |c| c + (to - c) * k);
                *cur = Some(if (to - v).abs() < 0.0005 { to } else { v });
            }
        };
        // the whole page, for the line along the top
        let total = d.document_element().map_or(1.0, |e| e.scroll_height() as f64) - fx::inner_h();
        let page = (scroll_y() / total.max(1.0)).clamp(0.0, 1.0);
        if f.page.is_none_or(|p| (p - page).abs() > 0.0005) {
            f.moved = now;
        }
        ease(&mut f.page, Some(page));
        top_line(&d, f.page.unwrap_or(0.0), now - f.moved < 900.0);
        cue(&d);
        ease(&mut f.p00, a);
        ease(&mut f.p01, b);
        ease(&mut f.word, c);
        paint(&d, f.p00.unwrap_or(0.0), f.p01.unwrap_or(0.0), f.word.unwrap_or(0.0), now / 1000.0);
    }

    pub fn start() -> fx::Guard {
        let mut g = fx::Guard::default();
        let Some(d) = fx::doc() else { return g };
        let mut list = Vec::new();
        if let Ok(nodes) = d.query_selector_all(".lc canvas[data-field]") {
            for i in 0..nodes.length() {
                let Some(el) = nodes.item(i).and_then(|n| n.dyn_into::<HtmlCanvasElement>().ok()) else { continue };
                let kind = match el.get_attribute("data-field").as_deref() {
                    Some("hero") => Kind::Hero,
                    Some("serp") => Kind::Serp,
                    Some("cluster") => Kind::Cluster,
                    Some("band") => Kind::Band,
                    Some("divider") => Kind::Divider,
                    Some("backdrop") => Kind::Backdrop,
                    _ => continue,
                };
                let Some(ctx) = el.get_context("2d").ok().flatten().and_then(|c| c.dyn_into::<Ctx>().ok()) else { continue };
                let mut c = Cv { el, ctx, w: 1.0, h: 1.0, kind };
                size(&mut c);
                list.push(c);
            }
        }
        let cvs = Rc::new(RefCell::new(list));
        fx::reveal(&mut g);
        if let Some(w) = fx::win() {
            let c2 = cvs.clone();
            fx::listen(
                &w.into(),
                "resize",
                move |_| {
                    if let Ok(mut l) = c2.try_borrow_mut() {
                        l.iter_mut().for_each(size);
                    }
                },
                &mut g,
            );
        }
        // With reduced motion the canvases draw once, at rest, and the text
        // sections jump straight to where the scroll is
        if fx::reduced() {
            if let Ok(l) = cvs.try_borrow() {
                l.iter().for_each(|c| draw(c, 4000.0));
            }
            fx::on_scroll_frame(
                || {
                    if let Some(d) = fx::doc() {
                        let (a, b, c) = targets(&d);
                        paint(&d, a.unwrap_or(0.0), b.unwrap_or(0.0), c.unwrap_or(0.0), 0.0);
                        let total = d.document_element().map_or(1.0, |e| e.scroll_height() as f64) - fx::inner_h();
                        top_line(&d, (scroll_y() / total.max(1.0)).clamp(0.0, 1.0), false);
                        cue(&d);
                    }
                },
                &mut g,
            );
            return g;
        }
        let state = Rc::new(RefCell::new(Follow::default()));
        type Loop = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;
        let lp: Loop = Rc::new(RefCell::new(None));
        let alive = Rc::new(Cell::new(true));
        {
            let (lp2, alive2, c3, st) = (lp.clone(), alive.clone(), cvs.clone(), state.clone());
            *lp.borrow_mut() = Some(Closure::new(move |now: f64| {
                if !alive2.get() {
                    return;
                }
                if let Ok(l) = c3.try_borrow() {
                    l.iter().for_each(|c| draw(c, now));
                }
                if let Ok(mut f) = st.try_borrow_mut() {
                    follow(&mut f, now);
                }
                if let Some(cb) = lp2.borrow().as_ref() {
                    fx::raf(cb);
                }
            }));
        }
        if let Some(cb) = lp.borrow().as_ref() {
            fx::raf(cb);
        }
        g.add(move || {
            alive.set(false);
            // a frame may still be queued; the closure has to outlive it
            std::mem::forget(lp);
        });
        g
    }
}
