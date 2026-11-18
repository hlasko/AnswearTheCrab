//! Five ways to read one topic, on a track that moves sideways as the page
//! scrolls down, and a way into each: "Wejdź" opens the viewer, the app
//! window on that view's scene, with the five views as tabs.
//!
//!   pytania     rows arrive by volume, dotted bars fill, two go to the plan
//!   przyimki    prepositions branch off the topic, one row is opened
//!   porownania  pairs land as cards, one opens its split and its questions
//!   alfabet     the alphabet is scanned, one letter shows what it holds
//!   sezon       the months rise, the peak lights, the deadline is drawn

use leptos::prelude::*;
use leptos::task::spawn_local;

use super::data::{fmt, fmt_f, QUESTIONS, TOPIC};
use super::scene::{Count, Layout, Scene, Size, Stage, Win};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Pytania,
    Przyimki,
    Porownania,
    Alfabet,
    Sezon,
}

pub const VIEWS: [(View, &str, &str, &str); 5] = [
    (View::Pytania, "pytania", "Pytania", "Lista pytań posortowana po wolumenie. Dodaj do planu te, na które warto odpowiedzieć."),
    (View::Przyimki, "przyimki", "Przyimki", "Z czym, bez czego, dla kogo. Otwórz przyimek i zobacz, ile ruchu niesie cały wiersz."),
    (View::Porownania, "porownania", "Porównania", "Pary, między którymi ludzie wybierają. Kliknij parę: kto wygrywa i o co dokładnie pytają."),
    (View::Alfabet, "alfabet", "Alfabet", "Temat z każdą literą alfabetu. Jasne pola mają pytania z wolumenem; najedź, żeby zajrzeć."),
    (View::Sezon, "sezon", "Sezon", "Kiedy ludzie pytają najczęściej. Szczyt jest w grudniu, więc tekst musi stać już we wrześniu."),
];

fn idx(v: View) -> usize {
    VIEWS.iter().position(|x| x.0 == v).unwrap_or(0)
}

fn size() -> Size {
    Size { wide: (1160.0, 640.0), compact: (358.0, 600.0), below: 760.0, rest: [(1000.0, 600.0), (300.0, 560.0)] }
}

/// The app window around every view scene: search, tabs, the count
fn chrome(view: View, wide: bool, label: &'static str, count: RwSignal<f64>, format: fn(f64) -> String, side: AnyView, body: AnyView) -> impl IntoView {
    let (_, slug, name, _) = VIEWS[idx(view)];
    view! {
        <Win url=format!("app.monoask.com/ekspres-do-kawy/{slug}") class="hd-win">
            <div class="hd-body">
                <div class="hd-bar">
                    <div class="hd-q">
                        <span class="hd-market">"PL · pl"</span>
                        <span class="hd-field"><span class="hd-typed">{TOPIC}</span></span>
                    </div>
                    {if wide {
                        view! { <div class="hd-tabs">{VIEWS.iter().map(|x| view! { <span data-on=(x.0 == view).then_some("")>{x.2}</span> }).collect_view()}</div> }.into_any()
                    } else {
                        view! { <span class="vd-tab1">{name}</span> }.into_any()
                    }}
                </div>
                <div class="hd-sub vd-sub">
                    <span class="hd-found">
                        <span class="hd-label">{label}</span>
                        <Count value=count format=format class="hd-count"/>
                    </span>
                    {side}
                </div>
                <div class="vd-main">{body}</div>
            </div>
        </Win>
    }
}

/* ------------------------------------------------------------ Pytania */

const Q_ROWS: [(&str, &str, u32, u32); 7] = [
    ("jak", "jak odkamienić ekspres do kawy", 14800, 34),
    ("który", "który ekspres do kawy do domu", 9900, 52),
    ("jak", "jak wybrać ekspres do kawy", 6600, 28),
    ("ile", "ile kosztuje dobry ekspres", 5400, 41),
    ("czy", "czy warto kupić ekspres kolbowy", 2900, 19),
    ("ile", "ile prądu zużywa ekspres", 2400, 22),
    ("dlaczego", "dlaczego ekspres nie spienia", 1900, 15),
];

#[component]
fn Pytania() -> impl IntoView {
    let sc = Scene::new();
    let rows = RwSignal::new(7usize);
    let bars = RwSignal::new(true);
    let added = RwSignal::new(vec![0usize, 2]);
    let count = RwSignal::new(1284.0);
    let plan = RwSignal::new(2.0);
    let run = Callback::new(move |_| {
        let tok = sc.begin();
        rows.try_set(0);
        bars.try_set(false);
        added.try_set(vec![]);
        count.try_set(0.0);
        plan.try_set(0.0);
        spawn_local(async move {
            let ok = || sc.alive(tok);
            sc.wait(500.0).await;
            count.try_set(1284.0);
            for n in 1..=7 {
                if !ok() { return; }
                rows.try_set(n);
                sc.wait(80.0).await;
            }
            sc.wait(250.0).await;
            bars.try_set(true);
            sc.wait(1000.0).await;
            if !ok() { return; }
            sc.move_to("add-0").await;
            sc.click().await;
            added.try_set(vec![0]);
            plan.try_set(1.0);
            sc.wait(650.0).await;
            if !ok() { return; }
            sc.move_to("add-2").await;
            sc.click().await;
            added.try_set(vec![0, 2]);
            plan.try_set(2.0);
        });
    });
    view! {
        <Stage class="hd vd vd--pytania" size=size() scene=sc run=run>
            {move || {
                let wide = sc.layout.get() == Layout::Wide;
                let n = if wide { 7 } else { 6 };
                let side = view! {
                    <span class="vd-plan" data-on=move || (!added.get().is_empty()).then_some("")>
                        <i></i>"Plan treści"<Count value=plan ms=400.0 class="vd-plan__n"/>
                    </span>
                }.into_any();
                let head = wide.then(|| view! {
                    <div class="vd-row vd-row--h"><span>"Modyfikator"</span><span>"Pytanie"</span><span class="vd-r">"Wolumen"</span><span></span><span class="vd-r">"KD"</span><span></span></div>
                });
                let body = view! {
                    <div class="vd-list">
                        {head}
                        {Q_ROWS.iter().take(n).enumerate().map(|(i, (m, t, v, kd))| {
                            let on = move || added.get().contains(&i);
                            let pct = f64::from(*v) / f64::from(Q_ROWS[0].2) * 100.0;
                            view! {
                                <div class="vd-row" data-on=move || (i < rows.get()).then_some("") data-added=move || on().then_some("") style=format!("--i:{i}")>
                                    {wide.then(|| view! { <span class="vd-mod">{*m}</span> })}
                                    <span class="vd-t">{*t}</span>
                                    <span class="vd-v vd-r">{fmt(*v)}</span>
                                    <span class="vd-bar"><span class="vd-bar__f" style=move || format!("width:{}%", if bars.get() { pct } else { 0.0 })></span></span>
                                    {wide.then(|| view! { <span class="vd-kd vd-r">{*kd}</span> })}
                                    <span class="vd-add" data-target=format!("add-{i}") data-cursor="pointer">{move || if on() { "✓" } else { "+" }}</span>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                }.into_any();
                chrome(View::Pytania, wide, "Znalezione pytania", count, fmt_f, side, body)
            }}
        </Stage>
    }
}

/* ----------------------------------------------------------- Przyimki */

const P_ROWS: [(&str, [(&str, u32); 3]); 5] = [
    ("z", [("młynkiem", 3600), ("mlekiem", 2100), ("ekranem", 480)]),
    ("bez", [("kapsułek", 2900), ("mleka", 1300), ("młynka", 720)]),
    ("na", [("raty", 2400), ("kapsułki", 1900), ("prezent", 1200)]),
    ("do", [("biura", 1600), ("kawiarni", 1100), ("kampera", 390)]),
    ("dla", [("dwojga", 880), ("alergika", 640), ("seniora", 210)]),
];

#[component]
fn Przyimki() -> impl IntoView {
    let sc = Scene::new();
    let preps = RwSignal::new(5usize);
    let words = RwSignal::new(15usize);
    let focus = RwSignal::new(Some(1usize));
    let count = RwSignal::new(312.0);
    let run = Callback::new(move |_| {
        let tok = sc.begin();
        preps.try_set(0);
        words.try_set(0);
        focus.try_set(None);
        count.try_set(0.0);
        spawn_local(async move {
            let ok = || sc.alive(tok);
            sc.wait(500.0).await;
            for n in 1..=5 {
                if !ok() { return; }
                preps.try_set(n);
                sc.wait(120.0).await;
            }
            sc.wait(300.0).await;
            count.try_set(312.0);
            for n in 1..=15 {
                if !ok() { return; }
                words.try_set(n);
                sc.wait(55.0).await;
            }
            sc.wait(800.0).await;
            if !ok() { return; }
            sc.move_to("prep-1").await;
            sc.click().await;
            focus.try_set(Some(1));
        });
    });
    view! {
        <Stage class="hd vd vd--przyimki" size=size() scene=sc run=run>
            {move || {
                let wide = sc.layout.get() == Layout::Wide;
                let rows = if wide { 5 } else { 4 };
                let hh = if wide { 76.0 } else { 84.0 };
                let cy = (rows - 1) as f64 * hh / 2.0;
                let lines = wide.then(|| {
                    let paths: Vec<String> = (0..rows).map(|i| {
                        let y = i as f64 * hh + 20.0;
                        let c = cy + 20.0;
                        let t = 196.0;
                        let r = (12.0_f64).min((y - c).abs() / 2.0);
                        let sy = (y - c).signum();
                        if (y - c).abs() < 0.5 {
                            format!("M180 {c}H232")
                        } else {
                            format!("M180 {c}H{}Q{t} {c} {t} {}V{}Q{t} {y} {} {y}H232", t - r, c + sy * r, y - sy * r, t + r)
                        }
                    }).collect();
                    view! {
                        <svg class="mv__lines" width="260" height=rows as f64 * hh aria-hidden="true">
                            {paths.into_iter().enumerate().map(|(i, d)| view! { <path d=d pathLength="1" class="mv__line" data-on=move || (i < preps.get()).then_some("")></path> }).collect_view()}
                        </svg>
                        <span class="vd-topic" style=format!("top:{}px", cy + 20.0)>{TOPIC}</span>
                    }
                });
                let body = view! {
                    <div class="vd-preps" data-focus=move || focus.get().is_some().then_some("")>
                        {lines}
                        {P_ROWS.iter().take(rows).enumerate().map(|(i, (p, ws))| {
                            let sum: u32 = ws.iter().map(|w| w.1).sum();
                            view! {
                                <div class="vd-prow" style=format!("top:{}px", i as f64 * hh)
                                    data-on=move || (i < preps.get()).then_some("")
                                    data-dim=move || focus.get().is_some_and(|f| f != i).then_some("")
                                    data-focus=move || (focus.get() == Some(i)).then_some("")>
                                    <span class="vd-prep" data-target=format!("prep-{i}") data-cursor="pointer">{*p}</span>
                                    <span class="vd-words">
                                        {ws.iter().take(if wide { 3 } else { 2 }).enumerate().map(|(j, (w, v))| view! {
                                            <span class="vd-word" data-on=move || (i * 3 + j < words.get()).then_some("")>{*w}<b>{fmt(*v)}</b></span>
                                        }).collect_view()}
                                    </span>
                                    {wide.then(|| view! { <span class="vd-sum">{format!("razem {} / mies.", fmt(sum))}</span> })}
                                </div>
                            }
                        }).collect_view()}
                    </div>
                }.into_any();
                chrome(View::Przyimki, wide, "Frazy z przyimkami", count, fmt_f, ().into_any(), body)
            }}
        </Stage>
    }
}

/* --------------------------------------------------------- Porównania */

const PAIRS: [(&str, &str, &str, u32); 6] = [
    ("kolbowy", "vs", "automatyczny", 4400),
    ("kapsułki", "albo", "ziarno", 3100),
    ("przelewowy", "czy", "kawiarka", 2600),
    ("espresso", "vs", "lungo", 2200),
    ("ciśnieniowy", "czy", "przelewowy", 1800),
    ("żarnowy", "czy", "nożowy", 1400),
];
const PAIR_QS: [(&str, u32); 3] = [("co lepsze kolbowy czy automatyczny", 1300), ("kolbowy czy automatyczny do domu", 880), ("różnica kolbowy a automatyczny", 590)];

#[component]
fn Porownania() -> impl IntoView {
    let sc = Scene::new();
    let cards = RwSignal::new(6usize);
    let open = RwSignal::new(true);
    let split = RwSignal::new(true);
    let count = RwSignal::new(48.0);
    let run = Callback::new(move |_| {
        let tok = sc.begin();
        cards.try_set(0);
        open.try_set(false);
        split.try_set(false);
        count.try_set(0.0);
        spawn_local(async move {
            let ok = || sc.alive(tok);
            sc.wait(500.0).await;
            count.try_set(48.0);
            for n in 1..=6 {
                if !ok() { return; }
                cards.try_set(n);
                sc.wait(110.0).await;
            }
            sc.wait(800.0).await;
            if !ok() { return; }
            sc.move_to("pair-0").await;
            sc.click().await;
            open.try_set(true);
            sc.wait(450.0).await;
            split.try_set(true);
        });
    });
    view! {
        <Stage class="hd vd vd--porownania" size=size() scene=sc run=run>
            {move || {
                let wide = sc.layout.get() == Layout::Wide;
                let body = view! {
                    <div class="vd-pairs">
                        {PAIRS.iter().take(if wide { 6 } else { 4 }).enumerate().map(|(i, (a, k, b, v))| view! {
                            <div class="vd-pair" data-target=format!("pair-{i}") data-cursor="pointer"
                                data-on=move || (i < cards.get()).then_some("")
                                data-sel=move || (open.get() && i == 0).then_some("")>
                                <span class="vd-pair__ab"><b>{*a}</b><i>{*k}</i><b>{*b}</b></span>
                                <span class="vd-pair__v">{format!("{} / mies.", fmt(*v))}</span>
                            </div>
                        }).collect_view()}
                    </div>
                    <div class="vd-detail" data-on=move || open.get().then_some("")>
                        <span class="hd-label">"Kto wygrywa"</span>
                        <p class="vd-detail__h">"kolbowy vs automatyczny"</p>
                        <div class="vd-split" data-on=move || split.get().then_some("")>
                            <span class="vd-split__a" style=move || format!("width:{}", if split.get() { "62%" } else { "50%" })>"kolbowy 62%"</span>
                            <span class="vd-split__b">"38%"</span>
                        </div>
                        <ul class="vd-dq">
                            {PAIR_QS.iter().take(if wide { 3 } else { 2 }).map(|(t, v)| view! { <li><span>{*t}</span><b>{fmt(*v)}</b></li> }).collect_view()}
                        </ul>
                        <span class="vd-detail__go">"Dodaj do planu"</span>
                    </div>
                }.into_any();
                chrome(View::Porownania, wide, "Pary do porównania", count, fmt_f, ().into_any(), body)
            }}
        </Stage>
    }
}

/* ------------------------------------------------------------ Alfabet */

const ALPHA: [char; 22] = ['a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'r', 's', 't', 'u', 'w', 'z'];

fn a_data(l: char) -> Option<(&'static str, u32)> {
    Some(match l {
        'a' => ("automatyczny", 8100),
        'b' => ("bez kapsułek", 2900),
        'c' => ("cena", 4400),
        'd' => ("do domu", 9900),
        'e' => ("elektryczny", 1300),
        'f' => ("filtr", 1600),
        'k' => ("kolbowy", 6600),
        'l' => ("ledowy", 210),
        'm' => ("mały", 2400),
        'n' => ("na kapsułki", 1900),
        'p' => ("przelewowy", 3600),
        's' => ("srebrny", 720),
        't' => ("tani", 5400),
        'z' => ("z młynkiem", 3600),
        _ => return None,
    })
}

#[component]
fn Alfabet() -> impl IntoView {
    let sc = Scene::new();
    let lit = RwSignal::new(22usize);
    let hover = RwSignal::new(true);
    let count = RwSignal::new(14.0);
    let run = Callback::new(move |_| {
        let tok = sc.begin();
        lit.try_set(0);
        hover.try_set(false);
        count.try_set(0.0);
        spawn_local(async move {
            let ok = || sc.alive(tok);
            sc.wait(500.0).await;
            count.try_set(14.0);
            for n in 1..=22 {
                if !ok() { return; }
                lit.try_set(n);
                sc.wait(50.0).await;
            }
            sc.wait(700.0).await;
            if !ok() { return; }
            sc.move_to("tile-t").await;
            hover.try_set(true);
        });
    });
    fn of22(n: f64) -> String {
        format!("{} / 22", n.round() as u32)
    }
    view! {
        <Stage class="hd vd vd--alfabet" size=size() scene=sc run=run>
            {move || {
                let wide = sc.layout.get() == Layout::Wide;
                let cols = if wide { 11 } else { 6 };
                let (tw, th, g) = if wide { (88.0, 150.0, 8.0) } else { (47.0, 62.0, 6.0) };
                let ti = 18usize;
                let (tc, tr) = ((ti % cols) as f64, (ti / cols) as f64);
                let pop = if wide {
                    format!("left:{}px;top:{}px", (tc + 1.0) * (tw + g) + 6.0, tr * (th + g))
                } else {
                    format!("left:0;top:{}px;width:{}px", 4.0 * (th + g) + 10.0, 6.0 * tw + 5.0 * g)
                };
                let body = view! {
                    <div class="vd-abc" style=format!("grid-template-columns:repeat({cols},{tw}px);grid-auto-rows:{th}px;gap:{g}px")>
                        {ALPHA.iter().enumerate().map(|(i, l)| {
                            let d = a_data(*l);
                            let has = d.is_some();
                            let is_t = *l == 't';
                            view! {
                                <div class="vd-tile" data-target=format!("tile-{l}")
                                    data-seen=move || (i < lit.get()).then_some("")
                                    data-on=move || (has && i < lit.get()).then_some("")
                                    data-hover=move || (is_t && hover.get()).then_some("")>
                                    <span class="vd-tile__l">{l.to_string()}</span>
                                    {d.filter(|_| wide).map(|(t, _)| view! { <span class="vd-tile__t">{t}</span> })}
                                    {d.map(|(_, v)| view! { <span class="vd-tile__v">{fmt(v)}</span> })}
                                </div>
                            }
                        }).collect_view()}
                    </div>
                    <div class="vd-pop" data-on=move || hover.get().then_some("") style=pop>
                        <span class="hd-label">"ekspres do kawy t…"</span>
                        {[("tani", 5400), ("termoblok", 590), ("tłokowy", 320)].into_iter().map(|(t, v)| view! {
                            <span class="vd-pop__r"><span>{t}</span><b>{fmt(v)}</b></span>
                        }).collect_view()}
                    </div>
                }.into_any();
                chrome(View::Alfabet, wide, "Litery z pytaniami", count, of22, ().into_any(), body)
            }}
        </Stage>
    }
}

/* -------------------------------------------------------------- Sezon */

const MONTHS: [&str; 12] = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];
const VOLS: [u32; 12] = [9800, 8100, 8400, 7200, 6900, 6100, 5800, 6400, 8000, 11200, 18400, 21600];

#[component]
fn Sezon() -> impl IntoView {
    let sc = Scene::new();
    let cols = RwSignal::new(12usize);
    let peak = RwSignal::new(true);
    let hover = RwSignal::new(true);
    let count = RwSignal::new(21600.0);
    let run = Callback::new(move |_| {
        let tok = sc.begin();
        cols.try_set(0);
        peak.try_set(false);
        hover.try_set(false);
        count.try_set(0.0);
        spawn_local(async move {
            let ok = || sc.alive(tok);
            sc.wait(500.0).await;
            count.try_set(21600.0);
            for n in 1..=12 {
                if !ok() { return; }
                cols.try_set(n);
                sc.wait(85.0).await;
            }
            sc.wait(700.0).await;
            peak.try_set(true);
            sc.wait(900.0).await;
            if !ok() { return; }
            sc.move_to("col-10").await;
            hover.try_set(true);
        });
    });
    view! {
        <Stage class="hd vd vd--sezon" size=size() scene=sc run=run>
            {move || {
                let wide = sc.layout.get() == Layout::Wide;
                let body = view! {
                    <div class="vd-season">
                        {VOLS.iter().enumerate().map(|(i, v)| {
                            let n = (f64::from(*v) / 1200.0).round() as usize;
                            let hot = i >= 10;
                            let m = if wide { MONTHS[i].to_string() } else { MONTHS[i].chars().take(1).collect() };
                            view! {
                                <div class="vd-col" data-target=format!("col-{i}") style=format!("--n:{n}")
                                    data-on=move || (i < cols.get()).then_some("")
                                    data-hot=move || (peak.get() && hot).then_some("")>
                                    {(i == 10).then(|| view! {
                                        <span class="vd-tip" data-on=move || hover.get().then_some("")>
                                            <b>"listopad"</b>{format!(" {} · ", fmt(*v))}<em>"+64% r/r"</em>
                                        </span>
                                    })}
                                    <span class="vd-col__dots">{(0..n).map(|_| view! { <i></i> }).collect_view()}</span>
                                    <span class="vd-col__m">{m}</span>
                                </div>
                            }
                        }).collect_view()}
                        <span class="vd-due" data-on=move || peak.get().then_some("")>
                            <span>{if wide { "Publikuj do września" } else { "Publikuj do IX" }}</span>
                        </span>
                    </div>
                }.into_any();
                chrome(View::Sezon, wide, "Szczyt w grudniu", count, fmt_f, ().into_any(), body)
            }}
        </Stage>
    }
}

fn scene_for(v: View) -> AnyView {
    match v {
        View::Pytania => view! { <Pytania/> }.into_any(),
        View::Przyimki => view! { <Przyimki/> }.into_any(),
        View::Porownania => view! { <Porownania/> }.into_any(),
        View::Alfabet => view! { <Alfabet/> }.into_any(),
        View::Sezon => view! { <Sezon/> }.into_any(),
    }
}

/* ------------------------------------------------------------ viewer */

/// Entering a view: the page dims and the app window opens on that view's
/// scene. Arrows step through them, Esc or the cross closes.
#[component]
fn Viewer(open: RwSignal<Option<View>>) -> impl IntoView {
    let close_btn = NodeRef::<leptos::html::Button>::new();
    let step = move |d: isize| {
        if let Some(v) = open.get_untracked() {
            let n = VIEWS.len() as isize;
            let i = (idx(v) as isize + d).rem_euclid(n) as usize;
            open.set(Some(VIEWS[i].0));
        }
    };

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        use super::fx;
        use wasm_bindgen::JsCast;
        if open.get().is_none() {
            return;
        }
        let mut g = fx::Guard::default();
        if let Some(b) = close_btn.get_untracked() {
            let _ = b.focus();
        }
        if let Some(html) = fx::doc().and_then(|d| d.document_element()).and_then(|e| e.dyn_into::<web_sys::HtmlElement>().ok()) {
            let _ = html.style().set_property("overflow", "hidden");
            g.add(move || {
                let _ = html.style().remove_property("overflow");
            });
        }
        if let Some(w) = fx::win() {
            let t: web_sys::EventTarget = w.into();
            fx::listen(&t, "keydown", move |e| {
                let Some(k) = e.dyn_ref::<web_sys::KeyboardEvent>() else { return };
                match k.key().as_str() {
                    "Escape" => open.set(None),
                    "ArrowRight" => step(1),
                    "ArrowLeft" => step(-1),
                    _ => {}
                }
            }, &mut g);
        }
        fx::keep(g);
    });

    move || {
        open.get().map(|v| {
            let i = idx(v);
            let (_, _, name, lede) = VIEWS[i];
            view! {
                <div class="vv" role="dialog" aria-modal="true" aria-label=format!("Widok: {name}")>
                    <div class="vv__bar">
                        <p class="mono vv__crumb">"02 / Widoki"</p>
                        <div class="vv__tabs" role="tablist" aria-label="Widoki">
                            {VIEWS.iter().enumerate().map(|(j, x)| {
                                let id = x.0;
                                view! {
                                    <button type="button" role="tab" class="vv__tab" aria-selected=(id == v).to_string() on:click=move |_| open.set(Some(id))>
                                        <span class="mono">{format!("{:02}", j + 1)}</span>{x.2}
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                        <button node_ref=close_btn type="button" class="vv__x" aria-label="Zamknij widoki" on:click=move |_| open.set(None)>"×"</button>
                    </div>
                    <div class="vv__body">
                        <div class="vv__copy">
                            <p class="mono vv__n">{format!("{:02} / {name}", i + 1)}</p>
                            <p class="vv__lede">{lede}</p>
                            <div class="vv__nav">
                                <button type="button" class="vv__step" aria-label="Poprzedni widok" on:click=move |_| step(-1)>"←"</button>
                                <button type="button" class="vv__step" aria-label="Następny widok" on:click=move |_| step(1)>"→"</button>
                            </div>
                        </div>
                        <div class="vv__stage">{scene_for(v)}</div>
                    </div>
                </div>
            }
        })
    }
}

/* ------------------------------------------------------------ the track */

const ALPHA_ON: [char; 14] = ['a', 'b', 'c', 'd', 'e', 'f', 'k', 'l', 'm', 'n', 'p', 's', 't', 'z'];

#[component]
pub fn Views() -> impl IntoView {
    let section = NodeRef::<leptos::html::Section>::new();
    let track = NodeRef::<leptos::html::Div>::new();
    let open = RwSignal::new(None::<View>);

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        use super::fx;
        use wasm_bindgen::JsCast;
        let (Some(sec), Some(tr)) = (section.get(), track.get()) else { return };
        let mut g = fx::Guard::default();
        let shift = std::rc::Rc::new(std::cell::Cell::new(0.0_f64));
        let fit = {
            let (sec, tr, shift) = (sec.clone(), tr.clone(), shift.clone());
            move || {
                let iw = fx::win().and_then(|w| w.inner_width().ok()).and_then(|v| v.as_f64()).unwrap_or(1280.0);
                let s = (f64::from(tr.scroll_width()) - iw).max(0.0);
                shift.set(s);
                let _ = sec.style().set_property("height", &format!("{}px", s + fx::inner_h() * 1.1));
            }
        };
        fit();
        let last_w = std::rc::Rc::new(std::cell::Cell::new(0.0_f64));
        fx::on_scroll_frame(
            move || {
                let iw = fx::win().and_then(|w| w.inner_width().ok()).and_then(|v| v.as_f64()).unwrap_or(0.0);
                if (iw - last_w.get()).abs() > 0.5 {
                    last_w.set(iw);
                    fit();
                }
                let p = fx::progress(&sec);
                if let Some(t) = tr.dyn_ref::<web_sys::HtmlElement>() {
                    let _ = t.style().set_property("transform", &format!("translate3d({:.1}px,0,0)", -p * shift.get()));
                }
            },
            &mut g,
        );
        fx::keep(g);
    });

    let mut top: Vec<_> = QUESTIONS.iter().collect();
    top.sort_by_key(|q| std::cmp::Reverse(q.v));
    top.truncate(5);
    let max = f64::from(top.first().map_or(1, |q| q.v));
    let go = move |v: View, name: &'static str| view! {
        <button type="button" class="panel__go" aria-label=format!("Wejdź w widok {name}") on:click=move |_| open.set(Some(v))>
            "Wejdź "<span aria-hidden="true">"→"</span>
        </button>
    };

    view! {
        <section class="views" id="widoki" node_ref=section>
            <div class="views__stick">
                <div class="views__head">
                    <p class="mono">"02 / Widoki"</p>
                    <h2 class="wide views__h">"Pięć sposobów, żeby przeczytać jeden temat"</h2>
                    <button type="button" class="btn btn--ghost views__enter" on:click=move |_| open.set(Some(View::Pytania))>
                        "Wejdź w widoki "<span aria-hidden="true">"→"</span>
                    </button>
                </div>
                <div class="views__track" node_ref=track>
                    <article class="panel panel--moss">
                        <header class="panel__top"><span class="mono">"01"</span><h3 class="wide">"Pytania"</h3>{go(View::Pytania, "Pytania")}</header>
                        <p class="panel__d">"jak, czy, dlaczego, który, gdzie, ile: posortowane po tym, ile osób pyta."</p>
                        <ul class="bars">
                            {top.iter().map(|q| view! {
                                <li>
                                    <span class="bars__t">{q.t}</span>
                                    <span class="bars__v mono">{fmt(q.v)}</span>
                                    <span class="bars__track"><span class="bars__fill" style=format!("width:{:.1}%", f64::from(q.v) / max * 100.0)></span></span>
                                </li>
                            }).collect_view()}
                        </ul>
                    </article>
                    <article class="panel panel--cream">
                        <header class="panel__top"><span class="mono">"02"</span><h3 class="wide">"Przyimki"</h3>{go(View::Przyimki, "Przyimki")}</header>
                        <p class="panel__d">"Co ludzie doklejają do hasła: z czym, bez czego, dla kogo."</p>
                        <ul class="preps">
                            {[("z", "młynkiem"), ("bez", "kapsułek"), ("dla", "dwojga"), ("do", "biura"), ("na", "raty")].into_iter().map(|(p, w)| view! {
                                <li><span class="preps__k">{TOPIC}</span><span class="preps__p mono">{p}</span><span class="preps__w">{w}</span></li>
                            }).collect_view()}
                        </ul>
                    </article>
                    <article class="panel panel--khaki">
                        <header class="panel__top"><span class="mono">"03"</span><h3 class="wide">"Porównania"</h3>{go(View::Porownania, "Porównania")}</header>
                        <p class="panel__d">"Między czym wybierają. Tu powstają artykuły, które sprzedają."</p>
                        <div class="vs">
                            {[("kolbowy", "vs", "automatyczny"), ("przelewowy", "czy", "kawiarka"), ("kapsułki", "albo", "ziarno")].into_iter().map(|(a, k, b)| view! {
                                <div class="vs__row"><span class="wide">{a}</span><span class="vs__k mono">{k}</span><span class="wide">{b}</span></div>
                            }).collect_view()}
                        </div>
                    </article>
                    <article class="panel panel--ink">
                        <header class="panel__top"><span class="mono">"04"</span><h3 class="wide">"Alfabet"</h3>{go(View::Alfabet, "Alfabet")}</header>
                        <p class="panel__d">"Temat z każdą literą. Ciemne pola mają pytania z wolumenem."</p>
                        <div class="abc">
                            {ALPHA.iter().map(|l| view! { <span class="abc__c" data-on=ALPHA_ON.contains(l).then_some("")>{l.to_string()}</span> }).collect_view()}
                        </div>
                    </article>
                    <article class="panel panel--petrol">
                        <header class="panel__top"><span class="mono">"05"</span><h3 class="wide">"Sezon"</h3>{go(View::Sezon, "Sezon")}</header>
                        <p class="panel__d">"Kiedy ludzie pytają najczęściej. Pisz, zanim zacznie się szczyt."</p>
                        <div class="season">
                            {[5usize, 4, 4, 3, 3, 2, 2, 3, 4, 6, 9, 11].into_iter().enumerate().map(|(i, h)| view! {
                                <div class="season__col">
                                    <span class="season__dots">{(0..h).map(|_| view! { <i data-hot=(i >= 10).then_some("")></i> }).collect_view()}</span>
                                    <span class="mono">{"SLMKMCLSWPLG".chars().nth(i).map(String::from)}</span>
                                </div>
                            }).collect_view()}
                        </div>
                    </article>
                </div>
            </div>
            <Viewer open=open/>
        </section>
    }
}
