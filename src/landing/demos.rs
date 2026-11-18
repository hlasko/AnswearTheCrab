//! The two product demos of the landing.
//!
//! Hero: the topic is typed into the joined search control, Szukaj is
//! pressed, and the map grows out of the topic: six modifiers branch off, the
//! questions arrive on their twigs, the counter rolls, volumes light up.
//!
//! SERP: in the topic's question table the cursor opens the top question's
//! card. The difficulty rolls to its score, the SERP features arrive as
//! joined pills with a yes or no, and the verdict lands last.

use leptos::prelude::*;
use leptos::task::spawn_local;

use super::data::{fmt, TOPIC};
use super::scene::{Bar, Count, Layout, Scene, Size, Stage, Win};

/* ------------------------------------------------------------ the map */

pub struct Node {
    pub x: f64,
    pub y: f64,
}
pub struct MapMod {
    pub label: &'static str,
    pub left: bool,
    pub x: f64,
    pub y: f64,
}
pub struct MapQ {
    pub m: usize,
    pub left: bool,
    pub x: f64,
    pub y: f64,
    pub text: Option<(&'static str, u32)>,
    pub w: f64,
}
pub struct MapGeo {
    pub width: f64,
    pub height: f64,
    pub center: (Node, f64),
    pub mods: Vec<MapMod>,
    pub qs: Vec<MapQ>,
    pub trunk: (f64, f64),
    pub twig: (f64, f64),
}

const MOD_HALF: f64 = 24.0;

/// A path from (x1,y1) along y1 to x = t, then an elbow to (x2, y2)
fn tail(t: f64, y1: f64, x2: f64, y2: f64) -> String {
    let r = 14.0_f64;
    let dy = y2 - y1;
    let dx = x2 - t;
    if dy.abs() < 1.0 {
        return format!("H{x2}");
    }
    let sy = dy.signum();
    let sx = dx.signum();
    let rr = r.min(dy.abs() / 2.0).min(dx.abs());
    format!("H{}Q{t} {y1} {t} {}V{}Q{t} {y2} {} {y2}H{x2}", t - sx * rr, y1 + sy * rr, y2 - sy * rr, t + sx * rr)
}

fn hero_geo() -> MapGeo {
    let m = |label, left, x, y| MapMod { label, left, x, y };
    let (l, r) = (270.0, 792.0);
    let q = |m: usize, left: bool, x: f64, y: f64, text: Option<(&'static str, u32)>, w: f64| MapQ { m, left, x, y, text, w };
    MapGeo {
        width: 1100.0,
        height: 400.0,
        center: (Node { x: 530.0, y: 200.0 }, 176.0),
        mods: vec![
            m("jak", true, 352.0, 72.0),
            m("ile", true, 352.0, 200.0),
            m("gdzie", true, 352.0, 328.0),
            m("czy", false, 708.0, 72.0),
            m("dlaczego", false, 708.0, 200.0),
            m("który", false, 708.0, 328.0),
        ],
        qs: vec![
            q(0, true, l, 44.0, Some(("jak odkamienić ekspres", 14800)), 0.0),
            q(0, true, l, 100.0, Some(("jak wybrać ekspres do kawy", 6600)), 0.0),
            q(1, true, l, 172.0, Some(("ile kosztuje dobry ekspres", 5400)), 0.0),
            q(1, true, l, 228.0, Some(("ile prądu zużywa ekspres", 2400)), 0.0),
            q(2, true, l, 300.0, Some(("gdzie naprawić ekspres", 1600)), 0.0),
            q(2, true, l, 356.0, None, 132.0),
            q(3, false, r, 44.0, Some(("czy warto kupić ekspres", 2900)), 0.0),
            q(3, false, r, 100.0, None, 150.0),
            q(4, false, r, 172.0, Some(("dlaczego ekspres nie spienia", 1900)), 0.0),
            q(4, false, r, 228.0, Some(("dlaczego kawa jest kwaśna", 1300)), 0.0),
            q(5, false, r, 300.0, Some(("który ekspres do domu", 9900)), 0.0),
            q(5, false, r, 356.0, None, 118.0),
        ],
        trunk: (430.0, 630.0),
        twig: (300.0, 762.0),
    }
}

/// The question map as the app draws it, revealed by the given counts
fn map_view(geo: MapGeo, center: RwSignal<bool>, mods: RwSignal<u32>, qs: RwSignal<u32>, vols: RwSignal<bool>) -> impl IntoView {
    let (c, cw) = (&geo.center.0, geo.center.1);
    let mut mod_lines = Vec::new();
    for (i, m) in geo.mods.iter().enumerate() {
        let dir = if m.left { -1.0 } else { 1.0 };
        let t = if m.left { geo.trunk.0 } else { geo.trunk.1 };
        let d = format!("M{} {}{}", c.x + dir * (cw / 2.0), c.y, tail(t, c.y, m.x - dir * MOD_HALF, m.y));
        mod_lines.push((d, i as u32));
    }
    let mut q_lines = Vec::new();
    for (i, q) in geo.qs.iter().enumerate() {
        let Some(m) = geo.mods.get(q.m) else { continue };
        let dir = if q.left { -1.0 } else { 1.0 };
        let t = if q.left { geo.twig.0 } else { geo.twig.1 };
        q_lines.push((format!("M{} {}{}", m.x + dir * MOD_HALF, m.y, tail(t, m.y, q.x, q.y)), i as u32));
    }
    let (w, h) = (geo.width, geo.height);
    let center_style = format!("left:{}px;top:{}px;width:{cw}px", c.x, c.y);
    view! {
        <div class="mv" style=format!("width:{w}px;height:{h}px")>
            <svg class="mv__lines" width=w height=h viewBox=format!("0 0 {w} {h}") aria-hidden="true">
                {mod_lines.into_iter().map(|(d, i)| view! { <path d=d pathLength="1" class="mv__line" data-on=move || (i < mods.get()).then_some("")></path> }).collect_view()}
                {q_lines.into_iter().map(|(d, i)| view! { <path d=d pathLength="1" class="mv__line mv__line--q" data-on=move || (i < qs.get()).then_some("")></path> }).collect_view()}
            </svg>
            <div class="mv__center" data-on=move || center.get().then_some("") style=center_style>{TOPIC}</div>
            {geo.mods.iter().enumerate().map(|(i, m)| {
                let i = i as u32;
                view! { <div class="mv__mod" data-on=move || (i < mods.get()).then_some("") style=format!("left:{}px;top:{}px", m.x, m.y)>{m.label}</div> }
            }).collect_view()}
            {geo.qs.iter().enumerate().map(|(i, q)| {
                let i = i as u32;
                let body = match q.text {
                    Some((t, v)) => view! {
                        <span class="mv__text">{t}<span class="mv__vol" data-on=move || vols.get().then_some("")>{fmt(v)}</span></span>
                    }.into_any(),
                    None => view! { <span class="mv__bar" style=format!("width:{}px", q.w)></span> }.into_any(),
                };
                view! {
                    <div class="mv__q" data-side=if q.left { "l" } else { "r" } data-on=move || (i < qs.get()).then_some("") style=format!("left:{}px;top:{}px", q.x, q.y)>
                        <i class="mv__dot"></i>
                        {body}
                    </div>
                }
            }).collect_view()}
        </div>
    }
}

/* ------------------------------------------------------------ hero */

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    Search,
    Done,
}

#[derive(Clone, Copy)]
struct HeroS {
    focus: RwSignal<bool>,
    typed: RwSignal<String>,
    phase: RwSignal<Phase>,
    center: RwSignal<bool>,
    mods: RwSignal<u32>,
    qs: RwSignal<u32>,
    vols: RwSignal<bool>,
    count: RwSignal<f64>,
}

impl HeroS {
    /// The poster: the finished map
    fn new() -> Self {
        Self {
            focus: RwSignal::new(false),
            typed: RwSignal::new(TOPIC.to_string()),
            phase: RwSignal::new(Phase::Done),
            center: RwSignal::new(true),
            mods: RwSignal::new(6),
            qs: RwSignal::new(12),
            vols: RwSignal::new(true),
            count: RwSignal::new(1284.0),
        }
    }
    fn reset(&self) {
        self.focus.try_set(false);
        self.typed.try_set(String::new());
        self.phase.try_set(Phase::Idle);
        self.center.try_set(false);
        self.mods.try_set(0);
        self.qs.try_set(0);
        self.vols.try_set(false);
        self.count.try_set(0.0);
    }
}

const C_MODS: [(&str, [(&str, u32); 2]); 3] = [
    ("jak", [("jak odkamienić ekspres", 14800), ("jak wybrać ekspres do kawy", 6600)]),
    ("który", [("który ekspres do domu", 9900), ("który ekspres kolbowy", 720)]),
    ("ile", [("ile kosztuje dobry ekspres", 5400), ("ile prądu zużywa ekspres", 2400)]),
];

/// The phone column: the map as a tree down the left edge
fn compact_map(s: HeroS) -> impl IntoView {
    let (top, step, trunk_x, mod_x, twig_x, q_x) = (22.0, 116.0, 22.0, 52.0, 66.0, 92.0);
    let mut paths = Vec::new();
    let mut qi = 0u32;
    for i in 0..C_MODS.len() {
        let my = top + 52.0 + i as f64 * step;
        paths.push((format!("M{trunk_x} {}V{}Q{trunk_x} {my} {} {my}H{}", top + 18.0, my - 12.0, trunk_x + 12.0, mod_x - 2.0), false, (i * 2) as u32));
        for j in 0..2 {
            let qy = my + 34.0 + j as f64 * 34.0;
            paths.push((format!("M{twig_x} {}V{}Q{twig_x} {qy} {} {qy}H{q_x}", my + 12.0, qy - 10.0, twig_x + 10.0), true, qi));
            qi += 1;
        }
    }
    view! {
        <div class="hd-cmap">
            <svg class="mv__lines" width="340" height="420" aria-hidden="true">
                {paths.into_iter().map(|(d, q, n)| view! {
                    <path d=d pathLength="1" class=if q { "mv__line mv__line--q" } else { "mv__line" }
                        data-on=move || (if q { s.qs.get() > n } else { s.mods.get() > n }).then_some("")></path>
                }).collect_view()}
            </svg>
            <div class="mv__center mv__center--c" data-on=move || s.center.get().then_some("") style=format!("left:8px;top:{top}px")>{TOPIC}</div>
            {C_MODS.iter().enumerate().map(|(i, (label, qs))| {
                let my = top + 52.0 + i as f64 * step;
                let n = (i * 2) as u32;
                view! {
                    <div>
                        <div class="mv__mod mv__mod--c" data-on=move || (s.mods.get() > n).then_some("") style=format!("left:{mod_x}px;top:{my}px")>{*label}</div>
                        {qs.iter().enumerate().map(|(j, (t, v))| {
                            let k = (i * 2 + j) as u32;
                            view! {
                                <div class="mv__q" data-side="r" data-on=move || (s.qs.get() > k).then_some("") style=format!("left:{q_x}px;top:{}px", my + 34.0 + j as f64 * 34.0)>
                                    <i class="mv__dot"></i>
                                    <span class="mv__text">{*t}<span class="mv__vol" data-on=move || s.vols.get().then_some("")>{fmt(*v)}</span></span>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                }
            }).collect_view()}
        </div>
    }
}

#[component]
pub fn HeroDemo() -> impl IntoView {
    let sc = Scene::new();
    let s = HeroS::new();
    let run = Callback::new(move |_| {
        let tok = sc.begin();
        s.reset();
        spawn_local(async move {
            let ok = || sc.alive(tok);
            sc.wait(700.0).await;
            if !ok() { return; }
            sc.move_to("field").await;
            sc.click().await;
            s.focus.try_set(true);
            sc.wait(250.0).await;
            for ch in TOPIC.chars() {
                if !ok() { return; }
                s.typed.update(|t| t.push(ch));
                sc.wait(55.0).await;
            }
            sc.wait(350.0).await;
            if !ok() { return; }
            sc.move_to("go").await;
            sc.click().await;
            s.phase.try_set(Phase::Search);
            s.focus.try_set(false);
            sc.move_to("rest").await;
            sc.wait(150.0).await;
            if !ok() { return; }
            s.center.try_set(true);
            sc.wait(450.0).await;
            for n in 1..=6 {
                if !ok() { return; }
                s.mods.try_set(n);
                sc.wait(110.0).await;
            }
            sc.wait(520.0).await;
            if !ok() { return; }
            s.count.try_set(1284.0);
            let nq = if sc.wide() { 12 } else { 6 };
            for n in 1..=nq {
                if !ok() { return; }
                s.qs.try_set(n);
                sc.wait(90.0).await;
            }
            s.phase.try_set(Phase::Done);
            sc.wait(600.0).await;
            s.vols.try_set(true);
        });
    });
    let size = Size { wide: (1160.0, 600.0), compact: (358.0, 560.0), below: 760.0, rest: [(760.0, 560.0), (300.0, 520.0)] };
    view! {
        <Stage class="hd" size=size scene=sc run=run>
            {move || {
                let wide = sc.layout.get() == Layout::Wide;
                view! {
                    <Win url="app.monoask.com/szukaj" class="hd-win">
                        <div class="hd-body">
                            <div class="hd-bar">
                                <div class="hd-q">
                                    <span class="hd-market">"PL · pl"</span>
                                    <span class="hd-field" data-target="field" data-cursor="ibeam" data-focus=move || s.focus.get().then_some("")>
                                        {move || { let t = s.typed.get(); if t.is_empty() {
                                            view! { <span class="hd-ph">"Wpisz temat"</span> }.into_any()
                                        } else {
                                            view! { <span class="hd-typed">{t}</span> }.into_any()
                                        } }}
                                        <i class="hd-caret" data-on=move || s.focus.get().then_some("")></i>
                                    </span>
                                    <span class="hd-go" data-target="go" data-cursor="pointer">
                                        {move || if s.phase.get() == Phase::Search {
                                            view! { <span class="hd-go__l"><span class="ss-spinner"></span>" Szukam"</span> }.into_any()
                                        } else {
                                            view! { <span class="hd-go__l">"Szukaj"</span> }.into_any()
                                        }}
                                    </span>
                                </div>
                                {wide.then(|| view! {
                                    <div class="hd-tabs"><span data-on="">"Pytania"</span><span>"Przyimki"</span><span>"Porównania"</span><span>"Alfabet"</span></div>
                                })}
                            </div>
                            <div class="hd-sub">
                                <span class="hd-found">
                                    <span class="hd-label">"Znalezione pytania"</span>
                                    <Count value=s.count ms=1400.0 class="hd-count"/>
                                </span>
                                {wide.then(|| view! { <span class="hd-meta">"Google · Polska · ostatnie 30 dni"</span> })}
                            </div>
                            <div class="hd-empty" data-on=move || (!s.center.get()).then_some("")>
                                <span class="hd-label">"Ostatnio badane"</span>
                                <span class="hd-recent">
                                    {(if wide { vec!["młynek do kawy", "kawa ziarnista", "espresso tonic", "syrop do kawy"] } else { vec!["młynek do kawy", "kawa ziarnista"] })
                                        .into_iter().map(|t| view! { <span>{t}</span> }).collect_view()}
                                </span>
                            </div>
                            {if wide {
                                view! { <div class="hd-map">{map_view(hero_geo(), s.center, s.mods, s.qs, s.vols)}</div> }.into_any()
                            } else {
                                compact_map(s).into_any()
                            }}
                        </div>
                    </Win>
                    <div data-target="rest" class="hd-rest"></div>
                }
            }}
        </Stage>
    }
}

/* ------------------------------------------------------------ SERP */

struct Row {
    q: Option<(&'static str, u32, u32)>,
    serp: [u8; 6],
}
const ROWS: [Row; 6] = [
    Row { q: Some(("jak odkamienić ekspres do kawy", 14800, 34)), serp: [1, 1, 1, 0, 2, 2] },
    Row { q: Some(("który ekspres do kawy do domu", 9900, 61)), serp: [0, 1, 1, 1, 2, 2] },
    Row { q: Some(("jak wybrać ekspres do kawy", 6600, 48)), serp: [1, 1, 0, 1, 2, 2] },
    Row { q: None, serp: [0, 1, 2, 2, 2, 2] },
    Row { q: None, serp: [0, 2, 1, 2, 2, 2] },
    Row { q: None, serp: [1, 2, 2, 2, 2, 2] },
];
const FEATURES: [(&str, bool); 4] = [("Featured snippet", true), ("Ludzie pytają też", true), ("Przegląd AI", true), ("Wideo", false)];

#[derive(Clone, Copy)]
struct SerpS {
    hover: RwSignal<bool>,
    open: RwSignal<bool>,
    kd: RwSignal<f64>,
    pills: RwSignal<usize>,
    verdict: RwSignal<bool>,
}

#[component]
pub fn SerpDemo() -> impl IntoView {
    let sc = Scene::new();
    let s = SerpS { hover: RwSignal::new(false), open: RwSignal::new(true), kd: RwSignal::new(34.0), pills: RwSignal::new(4), verdict: RwSignal::new(true) };
    let run = Callback::new(move |_| {
        let tok = sc.begin();
        s.hover.try_set(false);
        s.open.try_set(false);
        s.kd.try_set(0.0);
        s.pills.try_set(0);
        s.verdict.try_set(false);
        spawn_local(async move {
            let ok = || sc.alive(tok);
            sc.wait(800.0).await;
            if !ok() { return; }
            sc.move_to("row0").await;
            s.hover.try_set(true);
            sc.wait(350.0).await;
            sc.click().await;
            if !ok() { return; }
            s.open.try_set(true);
            sc.wait(300.0).await;
            s.kd.try_set(34.0);
            sc.wait(500.0).await;
            for n in 1..=4 {
                if !ok() { return; }
                s.pills.try_set(n);
                sc.wait(260.0).await;
            }
            sc.wait(500.0).await;
            s.verdict.try_set(true);
            sc.move_to("rest").await;
        });
    });
    let size = Size { wide: (960.0, 640.0), compact: (358.0, 620.0), below: 640.0, rest: [(300.0, 600.0), (120.0, 590.0)] };
    view! {
        <Stage class="sd" size=size scene=sc run=run>
            {move || {
                let wide = sc.layout.get() == Layout::Wide;
                let card = if wide { "left:560px;top:246px" } else { "left:14px;top:206px" };
                view! {
                    <Win url="app.monoask.com/ekspres-do-kawy/pytania" class="sd-win">
                        <div class="sd-body">
                            <div class="sd-head">
                                <span class="sd-crumb">{TOPIC}</span>
                                <span class="sd-tabs">
                                    <span data-on="">"Pytania"</span>
                                    {wide.then(|| view! { <span>"Przyimki"</span><span>"Porównania"</span> })}
                                </span>
                            </div>
                            <div class="sd-table">
                                <div class="sd-tr sd-th">
                                    <span>"Pytanie"</span>
                                    <span class="sd-num">"Wolumen"</span>
                                    {wide.then(|| view! { <span class="sd-num">"KD"</span><span>"SERP"</span> })}
                                </div>
                                {ROWS.iter().enumerate().map(|(i, r)| {
                                    let first = i == 0;
                                    let bars = [210.0, 250.0, 180.0];
                                    view! {
                                        <div class="sd-tr" data-target=first.then_some("row0") data-cursor=first.then_some("pointer")
                                            data-sel=move || (first && (s.hover.get() || s.open.get())).then_some("")>
                                            {match r.q {
                                                Some((q, _, _)) => view! { <span class="sd-q">{q}</span> }.into_any(),
                                                None => view! { <Bar w=bars[(i + 3) % 3] tone=2/> }.into_any(),
                                            }}
                                            <span class="sd-num">{match r.q {
                                                Some((_, v, _)) => fmt(v).into_any(),
                                                None => view! { <Bar w=40.0/> }.into_any(),
                                            }}</span>
                                            {wide.then(|| view! {
                                                <span class="sd-num">{match r.q {
                                                    Some((_, _, kd)) => view! { <span class="sd-kd" data-hard=(kd > 50).then_some("")>{kd}</span> }.into_any(),
                                                    None => view! { <Bar w=22.0/> }.into_any(),
                                                }}</span>
                                                <span class="sd-pix">{r.serp.iter().map(|v| view! { <i data-v=*v></i> }).collect_view()}</span>
                                            })}
                                        </div>
                                    }
                                }).collect_view()}
                            </div>
                        </div>
                    </Win>
                    <div class="ss-popover sd-card" data-show=move || s.open.get().then_some("")
                        style=format!("{card};--origin:{}", if wide { "top right" } else { "top" })>
                        <div class="sd-card__top">
                            <span class="sd-label">"Trudność frazy"</span>
                            <span class="sd-label">"SERP · top 10"</span>
                        </div>
                        <div class="sd-score">
                            <Count value=s.kd ms=1100.0 class="sd-big"/>
                            <span class="sd-of">"/100"</span>
                        </div>
                        <div class="sd-pills">
                            {FEATURES.iter().enumerate().map(|(i, (name, on))| view! {
                                <div class="sd-pill" data-on=move || (i < s.pills.get()).then_some("")>
                                    <span class="sd-pill__name">{*name}</span>
                                    <span class="sd-pill__yn" data-yes=on.then_some("")>{if *on { "TAK" } else { "NIE" }}</span>
                                </div>
                            }).collect_view()}
                        </div>
                        <div class="sd-verdict" data-on=move || s.verdict.get().then_some("")>
                            <i></i>
                            "Snippet trzyma strona bez marki: do wzięcia"
                        </div>
                    </div>
                    <div data-target="rest" class="sd-rest"></div>
                }
            }}
        </Stage>
    }
}
