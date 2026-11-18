//! The map, drawn by the reader's scroll. The section is tall; its stage is
//! sticky. Progress types the topic, draws the trunk lines to the modifiers,
//! then the twigs to the questions, then lights the volumes and runs the
//! counter. Each line and label carries its own window (--a, --b) and CSS
//! does the rest from --p, so scrolling re-renders nothing.

use leptos::prelude::*;

use super::data::{fmt, MODS, QUESTIONS};
#[cfg(feature = "hydrate")]
use super::data::TOPIC;

const STEPS: [(&str, &str, &str); 4] = [
    ("01", "Wpisz temat", "Jedno hasło. Bez listy słów kluczowych na start."),
    ("02", "Modyfikatory", "Pytajniki, które ludzie doklejają do hasła, w polskiej gramatyce."),
    ("03", "Pytania", "Prawdziwe zapytania z podpowiedzi Google, YouTube i Bing."),
    ("04", "Wolumen", "Ile razy w miesiącu ktoś o to pyta. Limonka: warto pisać."),
];
const AT: [f64; 4] = [0.0, 0.14, 0.4, 0.7];
const TOTAL: f64 = 1284.0;

pub struct Line {
    pub d: String,
    pub a: f64,
    pub b: f64,
    pub q: bool,
}

pub struct Label {
    pub x: f64,
    pub y: f64,
    pub a: f64,
    pub side: &'static str,
    pub mod_: bool,
    pub text: &'static str,
    pub vol: Option<u32>,
}

/// Along y1 to the turn at x = t, a rounded elbow, then along y2 to x2
fn run(t: f64, y1: f64, x2: f64, y2: f64, r: f64) -> String {
    let dy = y2 - y1;
    if dy.abs() < 1.0 {
        return format!("H{x2}");
    }
    let sx = if x2 - t < 0.0 { -1.0 } else { 1.0 };
    let sy = dy.signum();
    let rr = r.min(dy.abs() / 2.0);
    format!(
        "H{:.1}Q{t:.1} {y1:.1} {t:.1} {:.1}V{:.1}Q{t:.1} {y2:.1} {:.1} {y2:.1}H{x2:.1}",
        t - sx * rr,
        y1 + sy * rr,
        y2 - sy * rr,
        t + sx * rr
    )
}

pub fn map_layout(w: f64, h: f64) -> (Vec<Line>, Vec<Label>, bool) {
    let mut lines = Vec::new();
    let mut labels = Vec::new();
    let narrow = w < 1180.0;
    if !narrow {
        // Built from the edges in: question labels need ~320px outside their
        // dot, the topic pill sits in the middle, the modifiers halfway
        let g = (w * 0.04).clamp(16.0, 56.0);
        let cx = w / 2.0;
        let top = (h * 0.32).max(262.0);
        let bot = h - 190.0;
        let cy = (top + bot) / 2.0;
        let gap = (bot - top - 70.0) / 2.0;
        let cw = 240.0;
        let ex_l = (g + 330.0).max(cx - 560.0);
        let pill_l = cx - cw / 2.0;
        let mod_l = (ex_l + pill_l) / 2.0 - 6.0;
        for (i, m) in MODS.iter().enumerate() {
            let side = if i < 3 { "l" } else { "r" };
            let dir = if i < 3 { -1.0 } else { 1.0 };
            let row = (i % 3) as f64;
            let y = cy + (row - 1.0) * gap;
            let x = cx + dir * (cx - mod_l);
            let ex = cx + dir * (cx - ex_l);
            let trunk = cx + dir * (cx - (pill_l + mod_l + 36.0) / 2.0);
            let twig = cx + dir * (cx - (ex_l + mod_l - 36.0) / 2.0);
            let a = 0.14 + i as f64 * 0.035;
            lines.push(Line { d: format!("M{:.1} {cy:.1}{}", cx + dir * (cw / 2.0), run(trunk, cy, x - dir * 36.0, y, 20.0)), a, b: a + 0.09, q: false });
            labels.push(Label { x, y, a: a + 0.06, side: "c", mod_: true, text: m, vol: None });
            for (j, q) in QUESTIONS.iter().filter(|q| q.m == *m).take(2).enumerate() {
                let qy = y + if j == 0 { -30.0 } else { 30.0 };
                let qa = 0.4 + (i * 2 + j) as f64 * 0.018;
                lines.push(Line { d: format!("M{:.1} {y:.1}{}", x + dir * 36.0, run(twig, y, ex, qy, 12.0)), a: qa, b: qa + 0.06, q: true });
                labels.push(Label { x: ex, y: qy, a: qa + 0.04, side, mod_: false, text: q.t, vol: Some(q.v) });
            }
        }
    } else {
        // A tree down the left edge: topic, then each modifier with one question
        let top = (h * 0.27).max(210.0);
        let step = (h * 0.66 / 6.0).min(78.0);
        let tx = 20.0;
        for (i, m) in MODS.iter().enumerate() {
            let y = top + 46.0 + i as f64 * step;
            let a = 0.14 + i as f64 * 0.035;
            lines.push(Line { d: format!("M{tx} {:.1}V{:.1}Q{tx} {y:.1} {} {y:.1}H{}", top + 16.0, y - 12.0, tx + 12.0, tx + 30.0), a, b: a + 0.08, q: false });
            labels.push(Label { x: tx + 30.0, y, a: a + 0.06, side: "r", mod_: true, text: m, vol: None });
            if let Some(q) = QUESTIONS.iter().find(|q| q.m == *m) {
                let qa = 0.4 + i as f64 * 0.04;
                let my = y + step / 2.0;
                lines.push(Line { d: format!("M{} {:.1}V{:.1}Q{} {my:.1} {} {my:.1}H{}", tx + 46.0, y + 12.0, my - 10.0, tx + 46.0, tx + 56.0, tx + 72.0), a: qa, b: qa + 0.06, q: true });
                labels.push(Label { x: tx + 72.0, y: my, a: qa + 0.04, side: "r", mod_: false, text: q.t, vol: Some(q.v) });
            }
        }
    }
    (lines, labels, narrow)
}

#[component]
pub fn Tree() -> impl IntoView {
    let section = NodeRef::<leptos::html::Section>::new();
    let stage = NodeRef::<leptos::html::Div>::new();
    let typed = RwSignal::new(String::new());
    let count = RwSignal::new(0.0_f64);
    let step = RwSignal::new(0usize);
    let size = RwSignal::new((1280.0_f64, 800.0_f64));

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        use super::{data::seg, fx};
        let (Some(sec), Some(st)) = (section.get(), stage.get()) else { return };
        let mut g = fx::Guard::default();
        fx::on_scroll_frame(
            move || {
                let wh = (f64::from(st.client_width()), f64::from(st.client_height()));
                if wh.0 > 0.0 && size.get_untracked() != wh {
                    size.set(wh);
                }
                let p = fx::progress(&sec);
                fx::set_var(&sec, "--p", p);
                let n = (seg(p, 0.02, 0.12) * TOPIC.chars().count() as f64).round() as usize;
                let t: String = TOPIC.chars().take(n).collect();
                if typed.get_untracked() != t {
                    typed.set(t);
                }
                let c = (seg(p, 0.4, 0.82) * TOTAL).round();
                if count.get_untracked() != c {
                    count.set(c);
                }
                let s = AT.iter().rposition(|a| p >= *a).unwrap_or(0);
                if step.get_untracked() != s {
                    step.set(s);
                }
            },
            &mut g,
        );
        fx::keep(g);
    });

    let v = |a: f64, b: f64| format!("--a:{a:.4};--b:{b:.4}");
    view! {
        <section class="tree" id="mapa" node_ref=section>
            <div class="tree__stick" node_ref=stage>
                <div class="tree__head">
                    <p class="mono">"01 / Mapa pytań"</p>
                    <h2 class="wide tree__h">"Jeden temat. Setki pytań."</h2>
                </div>
                {move || {
                    let (w, h) = size.get();
                    let (lines, labels, narrow) = map_layout(w, h);
                    let topic_style = if narrow {
                        format!("left:8px;top:{:.1}px", (h * 0.27).max(210.0))
                    } else {
                        format!("left:{:.1}px;top:{:.1}px", w / 2.0, ((h * 0.32).max(262.0) + h - 190.0) / 2.0)
                    };
                    view! {
                        <svg class="tree__svg" width=w height=h aria-hidden="true">
                            {lines.into_iter().map(|l| view! {
                                <path d=l.d pathLength="1" class=if l.q { "tree__line tree__line--q" } else { "tree__line" } style=v(l.a, l.b)></path>
                            }).collect_view()}
                        </svg>
                        <div class="tree__topic" data-narrow=narrow.then_some("") style=topic_style>
                            <span>{move || typed.get()}</span>
                            <i class="tree__caret"></i>
                        </div>
                        {labels.into_iter().enumerate().map(|(i, l)| {
                            let vol = l.vol.map(|vol| {
                                let a = 0.7 + (i % 12) as f64 * 0.008;
                                view! {
                                    <span class="tree__vol" style=v(a, a + 0.04)>
                                        <span>{fmt(vol)}</span>
                                        <span class="tree__vol-on">{fmt(vol)}</span>
                                    </span>
                                }
                            });
                            view! {
                                <div class=if l.mod_ { "tree__lab tree__lab--mod" } else { "tree__lab tree__lab--q" } data-side=l.side
                                    style=format!("left:{:.1}px;top:{:.1}px;{}", l.x, l.y, v(l.a, l.a + 0.04))>
                                    {(!l.mod_).then(|| view! { <i class="tree__dot"></i> })}
                                    <span>{l.text}</span>
                                    {vol}
                                </div>
                            }
                        }).collect_view()}
                    }
                }}
                <div class="tree__foot">
                    <ol class="tree__steps">
                        {STEPS.iter().enumerate().map(|(i, (n, t, d))| view! {
                            <li data-on=move || (step.get() == i).then_some("") data-done=move || (i < step.get()).then_some("")>
                                <span class="mono">{*n}</span>
                                <b>{*t}</b>
                                <span class="tree__sd">{*d}</span>
                            </li>
                        }).collect_view()}
                    </ol>
                    <div class="tree__count">
                        <span class="mono">"Znalezione pytania"</span>
                        <span class="wide tree__n">{move || fmt(count.get() as u32)}</span>
                    </div>
                </div>
            </div>
        </section>
    }
}
