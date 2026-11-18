//! The viewer's own look: a palette (CSS tokens plus the colours the canvas
//! fields draw with), a heading face and a text face from the 50 most used
//! Google Fonts, a size step for each, and how the fields are drawn (ASCII,
//! dither, dots). Set as custom properties on the landing root, remembered
//! per viewer; ?palette= ?hfont= ?tfont= ?hs= ?ts= ?field= win for filming.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FieldMode {
    #[default]
    Ascii,
    Dither,
    Dots,
}

impl FieldMode {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "ascii" => Some(Self::Ascii),
            "dither" => Some(Self::Dither),
            "dots" => Some(Self::Dots),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Ascii => "ascii",
            Self::Dither => "dither",
            Self::Dots => "dots",
        }
    }
}

pub struct Canvas {
    pub ground: &'static str,
    pub dim: &'static str,
    pub bands: [&'static str; 5],
    pub bright: &'static str,
    pub streak: [&'static str; 4],
}

pub struct Palette {
    pub id: &'static str,
    pub name: &'static str,
    pub light: bool,
    /// moss, moss-2, moss-3, moss-line, cream, cream-2, ink, mute, mute-ink,
    /// ember, ember-soft, lime, lime-deep, petrol
    pub t: [&'static str; 14],
    pub canvas: Canvas,
}

const TOKENS: [&str; 14] = ["moss", "moss-2", "moss-3", "moss-line", "cream", "cream-2", "ink", "mute", "mute-ink", "ember", "ember-soft", "lime", "lime-deep", "petrol"];

pub const PALETTES: [Palette; 6] = [
    Palette {
        id: "petrol", name: "Petrol", light: false,
        t: ["#221f1c", "#2a2622", "#35302b", "#443e37", "#efe6d2", "#e2d7bf", "#171512", "#a39a88", "#6e6556", "#e2493b", "#e8807a", "#6fb3ae", "#2b6f7c", "#17424d"],
        canvas: Canvas { ground: "#221f1c", dim: "#2f2b27", bands: ["#17424d", "#1d5a4c", "#2b6f7c", "#14394a", "#24585f"], bright: "#efe6d2", streak: ["#e2493b", "#e2493b", "#e8807a", "#e3b14b"] },
    },
    Palette {
        id: "grafit", name: "Grafit", light: false,
        t: ["#1b1b1a", "#232322", "#2e2e2c", "#3d3d3a", "#ecebe6", "#dcdad3", "#121211", "#9b9a94", "#66655f", "#ff5b2e", "#ff9070", "#bdbcb4", "#5d5c57", "#2c2c2a"],
        canvas: Canvas { ground: "#1b1b1a", dim: "#2a2a28", bands: ["#343432", "#454542", "#5d5c57", "#2e2e2c", "#4f4f4b"], bright: "#ecebe6", streak: ["#ff5b2e", "#ff5b2e", "#ff9070", "#cfcdc4"] },
    },
    Palette {
        id: "kobalt", name: "Kobalt", light: false,
        t: ["#10152b", "#171d38", "#212846", "#2f375a", "#ece7da", "#dcd5c4", "#0b0f20", "#9a9db3", "#626783", "#ff6a3d", "#ff9a7a", "#8ab4ff", "#3557b0", "#1a2a66"],
        canvas: Canvas { ground: "#10152b", dim: "#1d2340", bands: ["#1a2a66", "#26408f", "#3557b0", "#152257", "#2f4fa0"], bright: "#ece7da", streak: ["#ff6a3d", "#ff6a3d", "#ff9a7a", "#f2c14e"] },
    },
    Palette {
        id: "mech", name: "Mech", light: false,
        t: ["#151c17", "#1c251f", "#26322a", "#34433a", "#ebe4cf", "#dcd3ba", "#0e130f", "#9aa294", "#66705f", "#e8a33a", "#f0c27a", "#9cc98a", "#3f7a4c", "#1f3d2a"],
        canvas: Canvas { ground: "#151c17", dim: "#222b24", bands: ["#1f3d2a", "#2d5a38", "#3f7a4c", "#183323", "#356b44"], bright: "#ebe4cf", streak: ["#e8a33a", "#e8a33a", "#f0c27a", "#e2493b"] },
    },
    Palette {
        id: "wino", name: "Wino", light: false,
        t: ["#1e1013", "#28161a", "#341e23", "#47292f", "#f2e5dc", "#e4d3c8", "#150a0c", "#b09a9c", "#7a6064", "#ff7a59", "#ffa48c", "#e6b4a6", "#8c3a44", "#4a1820"],
        canvas: Canvas { ground: "#1e1013", dim: "#2c1a1e", bands: ["#4a1820", "#6b2430", "#8c3a44", "#3a131a", "#7a2e3a"], bright: "#f2e5dc", streak: ["#ff7a59", "#ff7a59", "#ffa48c", "#f2c14e"] },
    },
    Palette {
        id: "papier", name: "Papier", light: true,
        t: ["#ece4d2", "#e3d9c4", "#d8ccb3", "#c6b89d", "#1e1b17", "#2d2924", "#f4eee1", "#6b6254", "#978c78", "#d63b2c", "#e0705f", "#2d7a74", "#8cc4bf", "#c9ddd8"],
        canvas: Canvas { ground: "#ece4d2", dim: "#ddd3bf", bands: ["#9cc4bd", "#7fae9a", "#4f8f8a", "#b5d1c9", "#6aa39c"], bright: "#1e1b17", streak: ["#d63b2c", "#d63b2c", "#e0705f", "#c9931f"] },
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Sans,
    Serif,
    Display,
    Mono,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Kind::Sans => "Bezszeryfowe",
            Kind::Serif => "Szeryfowe",
            Kind::Display => "Display",
            Kind::Mono => "Mono",
        }
    }
    fn fallback(self) -> &'static str {
        match self {
            Kind::Serif => "Georgia, serif",
            Kind::Mono => "ui-monospace, monospace",
            _ => "system-ui, sans-serif",
        }
    }
}

use Kind::{Display as D, Mono as M, Sans as S, Serif as R};

/// The 50 most used Google Fonts, each with the weights it ships, so a
/// request never asks for one it lacks.
pub const FONTS: [(&str, Kind, &str); 50] = [
    ("Roboto", S, "400;500;700;800"), ("Open Sans", S, "400;600;800"), ("Noto Sans", S, "400;600;800"),
    ("Montserrat", S, "400;600;800"), ("Poppins", S, "400;500;600;800"), ("Lato", S, "400;700;900"),
    ("Inter", S, "400;500;600;800"), ("Roboto Condensed", S, "400;600;800"), ("Oswald", D, "400;500;700"),
    ("Raleway", S, "400;600;800"), ("Nunito", S, "400;600;800"), ("Roboto Mono", M, "400;500;700"),
    ("Ubuntu", S, "400;500;700"), ("Playfair Display", R, "400;600;800"), ("Rubik", S, "400;500;600;800"),
    ("Merriweather", R, "400;700;900"), ("Roboto Slab", R, "400;600;800"), ("Nunito Sans", S, "400;600;800"),
    ("PT Sans", S, "400;700"), ("Kanit", S, "400;600;800"), ("Work Sans", S, "400;600;800"),
    ("Lora", R, "400;600;700"), ("Mulish", S, "400;600;800"), ("DM Sans", S, "400;500;600;800"),
    ("Fira Sans", S, "400;600;800"), ("Quicksand", S, "400;600;700"), ("Barlow", S, "400;600;800"),
    ("Inconsolata", M, "400;600;800"), ("Manrope", S, "400;600;800"), ("IBM Plex Sans", S, "400;600;700"),
    ("Titillium Web", S, "400;600;700;900"), ("Mukta", S, "400;600;800"), ("Noto Serif", R, "400;600;800"),
    ("PT Serif", R, "400;700"), ("Karla", S, "400;600;800"), ("Heebo", S, "400;600;800"),
    ("Libre Baskerville", R, "400;700"), ("Bebas Neue", D, "400"), ("Josefin Sans", S, "400;600;700"),
    ("Archivo", S, "400;600;800"), ("Source Sans 3", S, "400;600;800"), ("Space Grotesk", S, "400;500;700"),
    ("Libre Franklin", S, "400;600;800"), ("Cabin", S, "400;600;700"), ("Dosis", S, "400;600;800"),
    ("Outfit", S, "400;600;800"), ("Anton", D, "400"), ("Bitter", R, "400;600;800"),
    ("EB Garamond", R, "400;600;800"), ("Space Mono", M, "400;700"),
];

pub const SIZES: [&str; 4] = ["s", "m", "l", "xl"];
const H_SCALE: [f64; 4] = [0.84, 1.0, 1.12, 1.24];
const T_SCALE: [f64; 4] = [0.92, 1.0, 1.1, 1.2];

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Theme {
    pub palette: String,
    pub hfont: String,
    pub tfont: String,
    pub hs: String,
    pub ts: String,
}

impl Default for Theme {
    fn default() -> Self {
        Self { palette: "petrol".into(), hfont: "Archivo".into(), tfont: "Archivo".into(), hs: "m".into(), ts: "m".into() }
    }
}

impl Theme {
    /// Unknown values fall back to the default, field by field
    pub fn clean(mut self) -> Self {
        let d = Theme::default();
        if !PALETTES.iter().any(|p| p.id == self.palette) {
            self.palette = d.palette;
        }
        if !FONTS.iter().any(|f| f.0 == self.hfont) {
            self.hfont = d.hfont;
        }
        if !FONTS.iter().any(|f| f.0 == self.tfont) {
            self.tfont = d.tfont;
        }
        if !SIZES.contains(&self.hs.as_str()) {
            self.hs = d.hs;
        }
        if !SIZES.contains(&self.ts.as_str()) {
            self.ts = d.ts;
        }
        self
    }

    pub fn pal(&self) -> &'static Palette {
        palette(&self.palette)
    }

    /// The custom properties for the landing root
    pub fn style(&self) -> String {
        let p = self.pal();
        let mut s = String::new();
        for (k, v) in TOKENS.iter().zip(p.t.iter()) {
            s.push_str(&format!("--{k}:{v};"));
        }
        let (shade, lift) = if p.light { ("#fff", "#000") } else { ("#000", "#fff") };
        let hi = SIZES.iter().position(|x| *x == self.hs).unwrap_or(1);
        let ti = SIZES.iter().position(|x| *x == self.ts).unwrap_or(1);
        s.push_str(&format!(
            "--shade:{shade};--lift:{lift};color-scheme:{};--display:{};--sans:{};--fs-h:{};--fs-t:{};",
            if p.light { "light" } else { "dark" },
            stack(&self.hfont),
            stack(&self.tfont),
            H_SCALE[hi],
            T_SCALE[ti],
        ));
        s
    }
}

pub fn palette(id: &str) -> &'static Palette {
    PALETTES.iter().find(|p| p.id == id).unwrap_or(&PALETTES[0])
}

fn stack(name: &str) -> String {
    let k = FONTS.iter().find(|f| f.0 == name).map_or(Kind::Sans, |f| f.1);
    format!("'{name}', {}", k.fallback())
}

pub fn font_href(name: &str) -> Option<String> {
    let f = FONTS.iter().find(|f| f.0 == name)?;
    Some(format!("https://fonts.googleapis.com/css2?family={}:wght@{}&display=swap", f.0.replace(' ', "+"), f.2))
}

/// One request with only the glyphs of every font's own name
pub fn previews_href() -> String {
    let mut chars: Vec<char> = FONTS.iter().flat_map(|f| f.0.chars()).chain("Aa".chars()).collect();
    chars.sort_unstable();
    chars.dedup();
    let text: String = chars.into_iter().collect();
    let fam: Vec<String> = FONTS.iter().map(|f| format!("family={}", f.0.replace(' ', "+"))).collect();
    format!("https://fonts.googleapis.com/css2?{}&text={}&display=swap", fam.join("&"), urlencode(&text))
}

fn urlencode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Shared by every part of the landing
#[derive(Clone, Copy)]
pub struct Look {
    pub theme: RwSignal<Theme>,
    pub mode: RwSignal<FieldMode>,
}

const KEY: &str = "monoask-theme";
const KEY_MODE: &str = "monoask-field";

impl Look {
    pub fn new() -> Self {
        let look = Self { theme: RwSignal::new(Theme::default()), mode: RwSignal::new(FieldMode::default()) };
        // After hydration: read what the viewer chose, then keep it saved and
        // the chosen faces loaded
        #[cfg(feature = "hydrate")]
        {
            use super::fx;
            Effect::new(move |first: Option<()>| {
                if first.is_none() {
                    let mut t: Theme = fx::store_get(KEY).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
                    for (k, slot) in [("palette", &mut t.palette), ("hfont", &mut t.hfont), ("tfont", &mut t.tfont), ("hs", &mut t.hs), ("ts", &mut t.ts)] {
                        if let Some(v) = fx::query_param(k) {
                            *slot = v;
                        }
                    }
                    look.theme.set(t.clean());
                    let m = fx::query_param("field").or_else(|| fx::store_get(KEY_MODE)).and_then(|s| FieldMode::parse(&s));
                    if let Some(m) = m {
                        look.mode.set(m);
                    }
                }
            });
            Effect::new(move |_| {
                let t = look.theme.get();
                load_font("mk-font-h", &t.hfont);
                load_font("mk-font-t", &t.tfont);
            });
        }
        look
    }

    pub fn set(&self, f: impl FnOnce(&mut Theme)) {
        self.theme.update(|t| {
            f(t);
            *t = t.clone().clean();
        });
        #[cfg(feature = "hydrate")]
        if let Ok(s) = serde_json::to_string(&self.theme.get_untracked()) {
            super::fx::store_set(KEY, &s);
        }
    }

    pub fn set_mode(&self, m: FieldMode) {
        self.mode.set(m);
        #[cfg(feature = "hydrate")]
        super::fx::store_set(KEY_MODE, m.key());
    }
}

impl Default for Look {
    fn default() -> Self {
        Self::new()
    }
}

/// Archivo comes with the page; any other face is linked when chosen
#[cfg(feature = "hydrate")]
fn load_font(id: &str, name: &str) {
    use wasm_bindgen::JsCast;
    let Some(d) = super::fx::doc() else { return };
    if let Some(old) = d.get_element_by_id(id) {
        if old.get_attribute("data-font").as_deref() == Some(name) {
            return;
        }
        old.remove();
    }
    if name == "Archivo" {
        return;
    }
    let (Some(href), Some(head)) = (font_href(name), d.head()) else { return };
    if let Some(l) = d.create_element("link").ok().and_then(|e| e.dyn_into::<web_sys::HtmlLinkElement>().ok()) {
        l.set_id(id);
        l.set_rel("stylesheet");
        l.set_href(&href);
        let _ = l.set_attribute("data-font", name);
        let _ = head.append_child(&l);
    }
}

#[cfg(feature = "hydrate")]
fn load_previews() {
    use wasm_bindgen::JsCast;
    let Some(d) = super::fx::doc() else { return };
    if d.get_element_by_id("mk-font-previews").is_some() {
        return;
    }
    let Some(head) = d.head() else { return };
    if let Some(l) = d.create_element("link").ok().and_then(|e| e.dyn_into::<web_sys::HtmlLinkElement>().ok()) {
        l.set_id("mk-font-previews");
        l.set_rel("stylesheet");
        l.set_href(&previews_href());
        let _ = head.append_child(&l);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Slot {
    H,
    T,
}

/// The round "Aa" button and the panel it opens
#[component]
pub fn ThemePanel() -> impl IntoView {
    let look = expect_context::<Look>();
    let open = RwSignal::new(false);
    let slot = RwSignal::new(Slot::H);
    let kind = RwSignal::new(None::<Kind>);
    let q = RwSignal::new(String::new());
    let root = NodeRef::<leptos::html::Div>::new();

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        load_previews();
        use super::fx;
        use wasm_bindgen::JsCast;
        let mut g = fx::Guard::default();
        if let Some(w) = fx::win() {
            let t: web_sys::EventTarget = w.into();
            fx::listen(&t, "keydown", move |e| {
                if e.dyn_ref::<web_sys::KeyboardEvent>().is_some_and(|k| k.key() == "Escape") {
                    open.set(false);
                }
            }, &mut g);
            fx::listen(&t, "pointerdown", move |e| {
                let inside = root.get_untracked().zip(e.target().and_then(|t| t.dyn_into::<web_sys::Node>().ok()))
                    .is_some_and(|(r, n)| r.contains(Some(&n)));
                if !inside {
                    open.set(false);
                }
            }, &mut g);
        }
        fx::keep(g);
    });

    let list = move || {
        let s = q.get().trim().to_lowercase();
        let k = kind.get();
        FONTS.iter().filter(move |f| k.is_none_or(|k| f.1 == k) && (s.is_empty() || f.0.to_lowercase().contains(&s))).collect::<Vec<_>>()
    };
    let chosen = move || {
        let t = look.theme.get();
        if slot.get() == Slot::H { t.hfont } else { t.tfont }
    };

    view! {
        <div class="tp" node_ref=root data-open=move || open.get().then_some("")>
            <button class="tp__fab" type="button" aria-controls="tp-panel" aria-expanded=move || open.get().to_string() on:click=move |_| open.update(|o| *o = !*o)>
                <span class="tp__aa" aria-hidden="true">"Aa"</span>
                <span class="tp__fab-l">"Wygląd"</span>
            </button>
            <div class="tp__panel" id="tp-panel" role="dialog" aria-label="Wygląd strony" hidden=move || !open.get()>
                <div class="tp__head">
                    <p class="tp__title">"Wygląd"</p>
                    {move || (look.theme.get() != Theme::default()).then(|| view! {
                        <button class="tp__reset mono" type="button" on:click=move |_| look.set(|t| *t = Theme::default())>"Przywróć"</button>
                    })}
                    <button class="tp__x" type="button" aria-label="Zamknij" on:click=move |_| open.set(false)>"×"</button>
                </div>
                <div class="tp__scroll">
                    <section class="tp__sec">
                        <p class="tp__lab mono">"Paleta"</p>
                        <div class="tp__pals" role="radiogroup" aria-label="Paleta">
                            {PALETTES.iter().map(|p| {
                                let id = p.id;
                                view! {
                                    <button type="button" role="radio" class="tp__pal"
                                        aria-checked=move || (look.theme.get().palette == id).to_string()
                                        on:click=move |_| look.set(|t| t.palette = id.into())>
                                        <span class="tp__sw" style=format!("background:{}", p.t[0])>
                                            {[p.t[4], p.t[9], p.t[11], p.canvas.bands[2]].into_iter().map(|c| view! { <i style=format!("background:{c}")></i> }).collect_view()}
                                        </span>
                                        <span class="tp__pal-n">{p.name}</span>
                                    </button>
                                }
                            }).collect_view()}
                        </div>
                    </section>
                    <section class="tp__sec">
                        <p class="tp__lab mono">"Rozmiar"</p>
                        <SizeRow label="Nagłówki" heads=true/>
                        <SizeRow label="Tekst" heads=false/>
                    </section>
                    <section class="tp__sec tp__sec--fonts">
                        <p class="tp__lab mono">"Krój · 50 z Google Fonts"</p>
                        <div class="tp__slots" role="tablist" aria-label="Który krój">
                            {[(Slot::H, "Nagłówki"), (Slot::T, "Tekst")].into_iter().map(|(s, label)| view! {
                                <button type="button" role="tab" class="tp__slot" aria-selected=move || (slot.get() == s).to_string() on:click=move |_| slot.set(s)>
                                    <span class="tp__slot-k mono">{label}</span>
                                    {move || { let t = look.theme.get(); let n = if s == Slot::H { t.hfont } else { t.tfont };
                                        view! { <span class="tp__slot-v" style=format!("font-family:'{n}'")>{n.clone()}</span> } }}
                                </button>
                            }).collect_view()}
                        </div>
                        <input class="tp__search" type="search" placeholder="Szukaj kroju" aria-label="Szukaj kroju"
                            prop:value=move || q.get() on:input=move |e| q.set(event_target_value(&e))/>
                        <div class="tp__kinds">
                            {[None, Some(S), Some(R), Some(D), Some(M)].into_iter().map(|k| view! {
                                <button type="button" class="tp__kind" aria-pressed=move || (kind.get() == k).to_string() on:click=move |_| kind.set(k)>
                                    {k.map_or("Wszystkie", |k| k.label())}
                                </button>
                            }).collect_view()}
                        </div>
                        <ul class="tp__fonts" role="listbox" aria-label="Krój">
                            {move || {
                                let l = list();
                                if l.is_empty() {
                                    return view! { <li class="tp__none">"Nic nie pasuje"</li> }.into_any();
                                }
                                l.into_iter().map(|f| {
                                    let name = f.0;
                                    view! {
                                        <li>
                                            <button type="button" role="option" class="tp__font"
                                                aria-selected=move || (chosen() == name).to_string()
                                                on:click=move |_| { let s = slot.get_untracked(); look.set(|t| if s == Slot::H { t.hfont = name.into() } else { t.tfont = name.into() }) }>
                                                <span class="tp__font-n" style=format!("font-family:'{name}', system-ui")>{name}</span>
                                                <span class="tp__font-k mono">{f.1.label()}</span>
                                            </button>
                                        </li>
                                    }
                                }).collect_view().into_any()
                            }}
                        </ul>
                    </section>
                </div>
            </div>
        </div>
    }
}

#[component]
fn SizeRow(label: &'static str, heads: bool) -> impl IntoView {
    let look = expect_context::<Look>();
    view! {
        <div class="tp__size">
            <span class="tp__size-l">{label}</span>
            <div class="tp__seg" role="radiogroup" aria-label=format!("Rozmiar: {label}")>
                {SIZES.iter().map(|s| {
                    let s = *s;
                    view! {
                        <button type="button" role="radio"
                            aria-checked=move || {
                                let t = look.theme.get();
                                let on = if heads { t.hs == s } else { t.ts == s };
                                on.to_string()
                            }
                            on:click=move |_| look.set(|t| if heads { t.hs = s.into() } else { t.ts = s.into() })>
                            {s.to_uppercase()}
                        </button>
                    }
                }).collect_view()}
            </div>
        </div>
    }
}
