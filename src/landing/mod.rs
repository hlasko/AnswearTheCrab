//! The monoask landing: a long page that tells one research ("ekspres do
//! kawy") as you scroll. A living ASCII/dither/dot field behind the hero, the
//! question map drawn by scroll, the five views on a sideways track (each one
//! enterable as an app scene), questions pouring into clusters, the SERP card
//! demo, the SERP as a board, pricing, questions and the close.
//!
//! Everything renders on the server; the client adds motion. Styles live in
//! /monoask.css, scoped under `.mk` so the workspace styles stay apart.

// Much of this module only runs in the browser; the server build sees it unused
#![cfg_attr(not(feature = "hydrate"), allow(dead_code, unused))]

use leptos::prelude::*;

mod ascii;
mod clean;
mod data;
mod demos;
mod field;
#[cfg(feature = "hydrate")]
mod fx;
mod scene;
mod theme;
mod tree;
mod views;

pub use clean::{AsciiBackdrop, CleanLanding};
use data::{fmt, seg};
use field::{Field, Rect};
use theme::{FieldMode, Look, ThemePanel};

/// The page. `enter` is where "Zaloguj" and the calls to action lead.
#[component]
pub fn MonoaskLanding(enter: &'static str) -> impl IntoView {
    let look = Look::new();
    provide_context(look);
    provide_context(Enter(enter));
    let _ = seg;

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let mut g = fx::Guard::default();
        fx::reveal(&mut g);
        fx::keep(g);
    });

    view! {
        // Plain links in the page body: they load with the landing and leave
        // with it when the router moves on to the workspace
        <link rel="stylesheet" href="/monoask.css"/>
        <link rel="preconnect" href="https://fonts.googleapis.com"/>
        <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin=""/>
        <link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Archivo:wdth,wght@62..125,300..900&family=IBM+Plex+Mono:wght@400;500;600&display=swap"/>
        <div class="mk" data-palette=move || look.theme.with(|t| t.palette.clone()) style=move || look.theme.with(|t| t.style())>
            <Nav/>
            <FlowHero/>
            <section class="hero">
                <div class="hero__copy hero__copy--demo">
                    <p class="mono">"00 / Jak to wygląda"</p>
                    <p class="hero__lede">"Wpisz temat, a w kilka sekund dostajesz mapę pytań z wolumenem. Jeden temat na wejściu, gotowy plan treści na wyjściu."</p>
                </div>
                <div class="hero__demo"><demos::HeroDemo/></div>
            </section>
            <tree::Tree/>
            <views::Views/>
            <Clusters/>
            <SerpSection/>
            <SerpGrid/>
            <Features/>
            <Pricing/>
            <Faq/>
            <Finale/>
            <ThemePanel/>
        </div>
    }
}

#[derive(Clone, Copy)]
struct Enter(&'static str);

fn enter() -> &'static str {
    use_context::<Enter>().map_or("/sign-in", |e| e.0)
}

/// Updates `on` from a media query, on the client
fn media_signal(q: &'static str) -> RwSignal<bool> {
    let on = RwSignal::new(false);
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let mut g = fx::Guard::default();
        fx::on_scroll_frame(move || {
            let m = fx::media(q);
            if on.get_untracked() != m {
                on.set(m);
            }
        }, &mut g);
        fx::keep(g);
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = q;
    on
}

#[component]
fn Wordmark(#[prop(default = 22)] size: u32) -> impl IntoView {
    view! {
        <a class="wm" href="/" style=format!("font-size:{size}px") aria-label="monoask, strona główna">
            "monoask"<span class="wm__caret" aria-hidden="true"></span>
        </a>
    }
}

const MARKETS: [&str; 4] = ["PL · polski", "DE · deutsch", "UK · english", "CZ · čeština"];

/// The joined search control. Searching needs an account, so it leads in.
#[component]
fn SearchForm(id: &'static str) -> impl IntoView {
    let market = RwSignal::new(0usize);
    let to = enter();
    view! {
        <form class="q" role="search" action=to method="get">
            <button type="button" class="q__seg q__seg--market"
                aria-label=move || format!("Rynek: {}, zmień", MARKETS[market.get() % 4])
                on:click=move |_| market.update(|m| *m = (*m + 1) % 4)>
                {move || MARKETS[market.get() % 4]}
            </button>
            <label class="q__seg q__seg--input" for=id>
                <input id=id name="q" placeholder="Wpisz temat, np. ekspres do kawy" autocomplete="off"/>
            </label>
            <button class="q__seg q__go" aria-label="Szukaj pytań">
                <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M5 12h14M13 6l6 6-6 6"/></svg>
            </button>
        </form>
    }
}

#[component]
fn Nav() -> impl IntoView {
    let to = enter();
    view! {
        <header class="nav">
            <div class="nav__in">
                <Wordmark/>
                <nav class="nav__links" aria-label="Sekcje">
                    <a href="#mapa">"Mapa pytań"</a>
                    <a href="#widoki">"Widoki"</a>
                    <a href="#serp">"SERP"</a>
                    <a href="#cennik">"Cennik"</a>
                </nav>
                <div class="nav__cta">
                    <a class="nav__login" href=to>"Zaloguj"</a>
                    <a class="btn" href=to>"Zacznij za darmo"</a>
                </div>
            </div>
        </header>
    }
}

/// The hero is a living field: every mark a query, every stream a way people
/// phrase one topic. The copy sits in a quiet pool where the field goes dark.
#[component]
fn FlowHero() -> impl IntoView {
    let look = expect_context::<Look>();
    let narrow = media_signal("(max-width: 760px)");
    let quiet = Signal::derive(move || {
        if narrow.get() {
            vec![Rect { x: 0.0, y: 0.0, w: 1.0, h: 0.62 }]
        } else {
            vec![Rect { x: 0.0, y: 0.06, w: 0.5, h: 0.84 }]
        }
    });
    let bands = Signal::derive(move || if narrow.get() { 30.0 } else { 36.0 });
    view! {
        <section class="fh">
            <Field class="fh__cv" mode=look.mode quiet=quiet seed=11.0 bands=bands/>
            <div class="fh__copy">
                <p class="mono fh__eyebrow">"Badanie pytań i SERP · 62 rynki"</p>
                <h1 class="wide fh__h">"O co pytają,"<br/><span class="fh__em">"zanim kupią?"</span></h1>
                <p class="fh__lede">"Każda kropka to zapytanie, każdy strumień to sposób, w jaki ludzie pytają o Twój temat. monoask zbiera je z podpowiedzi wyszukiwarki, liczy wolumen i pokazuje, kto dziś trzyma SERP."</p>
                <div class="fh__search">
                    <SearchForm id="hero-q"/>
                    <p class="mono fh__hint">"3 wyszukania dziennie za darmo · bez karty"</p>
                </div>
            </div>
            <div class="fh__key">
                <div class="fh__modes" role="radiogroup" aria-label="Sposób rysowania tła">
                    {[(FieldMode::Ascii, "ASCII"), (FieldMode::Dither, "Dither"), (FieldMode::Dots, "Kropki")].into_iter().map(|(m, label)| view! {
                        <button type="button" role="radio" aria-checked=move || (look.mode.get() == m).to_string()
                            data-on=move || (look.mode.get() == m).then_some("") on:click=move |_| look.set_mode(m)>{label}</button>
                    }).collect_view()}
                </div>
                <span class="mono fh__tip">"porusz kursorem"</span>
            </div>
        </section>
    }
}

const TOPICS: [(&str, u32); 5] = [("Odkamienianie", 38), ("Wybór do domu", 54), ("Mleko i pianka", 21), ("Koszty i prąd", 17), ("Naprawa", 12)];

/// Questions pour upward and gather into topics: the streams rise from the
/// bottom first, then the ringed discs open, then the topic names land.
#[component]
fn Clusters() -> impl IntoView {
    let look = expect_context::<Look>();
    let narrow = media_signal("(max-width: 760px)");
    let p = RwSignal::new(1.0_f64);
    let labels = RwSignal::new(false);
    let section = NodeRef::<leptos::html::Section>::new();

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let Some(sec) = section.get() else { return };
        let mut g = fx::Guard::default();
        fx::on_scroll_frame(move || {
            let v = fx::progress(&sec);
            fx::set_var(&sec, "--p", v);
            p.set(seg(v, 0.05, 0.85));
            let on = v > 0.78;
            if labels.get_untracked() != on {
                labels.set(on);
            }
        }, &mut g);
        fx::keep(g);
    });

    let sinks = Signal::derive(move || {
        if narrow.get() {
            vec![(0.18, 0.27), (0.5, 0.22), (0.82, 0.27)]
        } else {
            vec![(0.1, 0.3), (0.3, 0.24), (0.5, 0.32), (0.7, 0.25), (0.9, 0.3)]
        }
    });
    view! {
        <section class="cl" node_ref=section>
            <div class="cl__stick">
                <Field class="cl__cv" mode=look.mode seed=23.0 sinks=sinks progress=p speed=0.8/>
                <div class="cl__copy">
                    <p class="mono">"03 / Klastry"</p>
                    <h2 class="wide cl__h">"Pytania spływają w tematy"</h2>
                    <p class="cl__p">"Setki sformułowań układają się w kilka klastrów. Jeden klaster to jeden tekst do napisania."</p>
                </div>
                <ul class="cl__topics" data-on=move || labels.get().then_some("")>
                    {TOPICS.iter().enumerate().map(|(i, (t, n))| view! {
                        <li style=format!("transition-delay:{}ms", i * 80)><b>{*t}</b><span class="mono">{format!("{n} pytań")}</span></li>
                    }).collect_view()}
                </ul>
            </div>
        </section>
    }
}

#[component]
fn SerpSection() -> impl IntoView {
    view! {
        <section class="serp" id="serp">
            <div class="serp__in">
                <div class="serp__head">
                    <p class="mono serp__k">"04 / SERP"</p>
                    <h2 class="wide serp__h">"Pytanie to połowa."<br/><span class="hl hl--ember">"Druga to SERP."</span></h2>
                    <p class="serp__p">"Kliknij pytanie, a monoask sprawdzi pierwszą dziesiątkę: trudność frazy, kto trzyma snippet, czy jest blok „Ludzie pytają też”, czy Google pokazuje przegląd AI. Zielone znaczy: da się wejść."</p>
                </div>
                <div class="serp__demo"><demos::SerpDemo/></div>
            </div>
        </section>
    }
}

const COLS: usize = 16;
const ROWS: usize = 10;

/// 1 snippet free to take, 2 AI overview, 3 People also ask, 0 plain link
fn kind(c: usize, r: usize) -> u8 {
    let h = ((c as f64) * 12.9898 + (r as f64) * 78.233).sin() * 43758.5453;
    let f = h - h.floor();
    match r {
        0 => if f < 0.38 { 1 } else if f < 0.7 { 2 } else { 0 },
        1 | 2 => if f < 0.3 { 3 } else if f < 0.4 { 2 } else { 0 },
        5 => if f < 0.25 { 3 } else { 0 },
        _ => if f < 0.06 { 1 } else { 0 },
    }
}

const STATS: [(f64, &str, f64, f64); 3] = [
    (1284.0, "pytań dla jednego tematu, średnio", 0.05, 0.45),
    (160.0, "wyników sprawdzonych na tej siatce", 0.15, 0.6),
    (6.0, "snippetów do wzięcia: zielone pola na górze", 0.3, 0.75),
];

/// The first page of Google for sixteen questions, as a board of dots
#[component]
fn SerpGrid() -> impl IntoView {
    let section = NodeRef::<leptos::html::Section>::new();
    let nums = [RwSignal::new(0.0_f64), RwSignal::new(0.0), RwSignal::new(0.0)];

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let Some(sec) = section.get() else { return };
        let mut g = fx::Guard::default();
        fx::on_scroll_frame(move || {
            let p = fx::progress(&sec);
            fx::set_var(&sec, "--p", p);
            for (i, (n, _, a, b)) in STATS.iter().enumerate() {
                let v = (seg(p, *a, *b) * n).round();
                if nums[i].get_untracked() != v {
                    nums[i].set(v);
                }
            }
        }, &mut g);
        fx::keep(g);
    });

    view! {
        <section class="grid" node_ref=section>
            <div class="grid__stick">
                <div class="grid__left">
                    <p class="mono">"05 / Pierwsza strona"</p>
                    <h2 class="wide grid__h">"Zobacz SERP jak planszę"</h2>
                    <div class="grid__stats">
                        {STATS.iter().enumerate().map(|(i, (_, label, _, _))| view! {
                            <div class="stat">
                                <span class="wide stat__n">{move || fmt(nums[i].get() as u32)}</span>
                                <span class="stat__l">{*label}</span>
                            </div>
                        }).collect_view()}
                    </div>
                </div>
                <div class="grid__right">
                    <div class="px" role="img" aria-label="Siatka 16 pytań na 10 pozycji wyników, pola pokolorowane według funkcji SERP">
                        <div class="px__rows mono" aria-hidden="true">{(1..=ROWS).map(|r| view! { <span>{r}</span> }).collect_view()}</div>
                        <div class="px__g">
                            {(0..ROWS * COLS).map(|i| {
                                let (c, r) = (i % COLS, i / COLS);
                                view! { <i class="px__c" data-k=kind(c, r) style=format!("--t:{:.3}", 0.05 + c as f64 * 0.028 + r as f64 * 0.022)></i> }
                            }).collect_view()}
                        </div>
                    </div>
                    <ul class="px__key">
                        <li><i data-k="1"></i>"Snippet do wzięcia"</li>
                        <li><i data-k="2"></i>"Przegląd AI"</li>
                        <li><i data-k="3"></i>"Ludzie pytają też"</li>
                        <li><i data-k="0"></i>"Zwykły wynik"</li>
                    </ul>
                </div>
            </div>
        </section>
    }
}

const FEATURES: [(&str, &str); 6] = [
    ("Monitoring tematów", "Co tydzień nowe pytania w Twoich tematach trafiają na pulpit i do maila."),
    ("Historia SERP", "Kto wszedł do top 10, kto wypadł, kiedy pojawił się przegląd AI."),
    ("Eksport i API", "CSV, Arkusze Google albo REST: pytania z wolumenem prosto do Twojego planu."),
    ("Raporty do udostępnienia", "Link do mapy pytań dla klienta, bez zakładania konta."),
    ("Klastry tematów", "Pytania pogrupowane w artykuły: jeden klaster, jeden tekst."),
    ("62 rynki i języki", "Polska, DACH, Czechy, UK i dalej, każdy z własnymi podpowiedziami."),
];

#[component]
fn Features() -> impl IntoView {
    view! {
        <section class="feat">
            <div class="feat__in">
                <p class="mono feat__k">"06 / Reszta warsztatu"</p>
                <div class="feat__grid">
                    {FEATURES.iter().enumerate().map(|(i, (t, d))| view! {
                        <div class="feat__item" data-reveal="" style=format!("transition-delay:{}ms", (i % 3) * 80)>
                            <span class="feat__n mono">{format!("{:02}", i + 1)}</span>
                            <h3 class="feat__t">{*t}</h3>
                            <p class="feat__d">{*d}</p>
                        </div>
                    }).collect_view()}
                </div>
            </div>
        </section>
    }
}

struct Plan {
    name: &'static str,
    price: &'static str,
    per: &'static str,
    note: &'static str,
    items: &'static [&'static str],
    cta: &'static str,
    hot: bool,
}

const PLANS: [Plan; 3] = [
    Plan { name: "Start", price: "0", per: "zł", note: "na zawsze", items: &["3 wyszukania dziennie", "Mapa pytań i lista", "Polska i 4 inne rynki"], cta: "Zacznij za darmo", hot: false },
    Plan { name: "Pro", price: "99", per: "zł / mies.", note: "dla jednej osoby", items: &["Bez limitu wyszukań", "SERP i trudność frazy", "Monitoring 25 tematów", "Eksport CSV i Arkusze"], cta: "Wypróbuj Pro 14 dni", hot: true },
    Plan { name: "Agencja", price: "349", per: "zł / mies.", note: "do 10 osób", items: &["Wszystko z Pro", "Monitoring 200 tematów", "Raporty z Twoim logo", "API i 62 rynki"], cta: "Porozmawiajmy", hot: false },
];

#[component]
fn Pricing() -> impl IntoView {
    let to = enter();
    view! {
        <section class="price" id="cennik">
            <div class="price__in">
                <div class="price__head">
                    <p class="mono">"07 / Cennik"</p>
                    <h2 class="wide price__h">"Płać za tematy, nie za słowa kluczowe."</h2>
                </div>
                <div class="price__grid">
                    {PLANS.iter().map(|p| view! {
                        <div class="plan" data-hot=p.hot.then_some("") data-reveal="">
                            <div class="plan__top">
                                <span class="plan__name">{p.name}</span>
                                {p.hot.then(|| view! { <span class="plan__tag mono">"Najczęściej"</span> })}
                            </div>
                            <div class="plan__price"><span class="wide plan__n">{p.price}</span><span class="plan__per">{p.per}</span></div>
                            <span class="plan__note mono">{p.note}</span>
                            <ul class="plan__list">{p.items.iter().map(|it| view! { <li>{*it}</li> }).collect_view()}</ul>
                            <a class=if p.hot { "btn btn--ink" } else { "btn btn--ghost" } href=to>{p.cta}</a>
                        </div>
                    }).collect_view()}
                </div>
            </div>
        </section>
    }
}

const FAQ: [(&str, &str); 4] = [
    ("Skąd biorą się pytania?", "Z podpowiedzi wyszukiwarek (Google, YouTube, Bing, Amazon) odpytywanych dla tematu z każdym modyfikatorem i literą alfabetu, na wybranym rynku i w wybranym języku."),
    ("Czym to się różni od narzędzia do słów kluczowych?", "Narzędzia do słów kluczowych zaczynają od fraz, które już znasz. monoask zaczyna od tematu i pokazuje, jak ludzie go formułują: pytaniami, porównaniami, przyimkami."),
    ("Skąd jest wolumen i trudność?", "Wolumen to średnia miesięczna z ostatnich 12 miesięcy. Trudność liczymy z siły stron w pierwszej dziesiątce i z tego, ile miejsca zabierają funkcje SERP."),
    ("Czy działa dla polskiego?", "Tak, polski jest naszym pierwszym językiem. Modyfikatory i przyimki są ułożone pod polską gramatykę, a nie przetłumaczone z angielskiego."),
];

#[component]
fn Faq() -> impl IntoView {
    view! {
        <section class="faq">
            <div class="faq__in">
                <h2 class="wide faq__h">"Pytania o monoask"</h2>
                <div class="faq__list">
                    {FAQ.iter().map(|(q, a)| view! {
                        <details class="faq__item">
                            <summary>{*q}<span class="faq__x" aria-hidden="true"></span></summary>
                            <p>{*a}</p>
                        </details>
                    }).collect_view()}
                </div>
            </div>
        </section>
    }
}

/// The close: the name rises letter by letter as the section comes up, then
/// the search one more time and the footer.
#[component]
fn Finale() -> impl IntoView {
    let section = NodeRef::<leptos::html::Section>::new();
    let to = enter();
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let Some(sec) = section.get() else { return };
        let mut g = fx::Guard::default();
        fx::on_scroll_frame(move || fx::set_var(&sec, "--v", fx::pass(&sec)), &mut g);
        fx::keep(g);
    });
    view! {
        <section class="fin" node_ref=section>
            <div class="fin__in">
                <h2 class="fin__h">
                    <span class="fin__q">"Twój temat ma już swoje pytania."</span>
                    <span class="fin__q fin__q--b">"Sprawdź które."</span>
                </h2>
                <div class="fin__search"><SearchForm id="fin-q"/></div>
            </div>
            <Field class="fin__band" mode=Signal::stored(FieldMode::Dither) seed=41.0 bands=22.0/>
            <div class="fin__word wide" aria-hidden="true">
                {"monoask".chars().enumerate().map(|(i, l)| view! { <span style=format!("--i:{i}")>{l.to_string()}</span> }).collect_view()}
            </div>
            <footer class="foot">
                <Wordmark size=18/>
                <span class="foot__links">
                    <a href="#mapa">"Mapa pytań"</a>
                    <a href="#serp">"SERP"</a>
                    <a href="#cennik">"Cennik"</a>
                    <a href=to>"Pulpit"</a>
                </span>
                <span class="mono foot__c">"© 2026 monoask"</span>
            </footer>
        </section>
    }
}
