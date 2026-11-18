//! A small scene kit for the product demos: a stage that keeps its design
//! size and scales to its box (with a separate design for phones), a window
//! with a bar and an address pill, a cursor that travels to named targets
//! and presses, and a rolling counter. Scripts are async: they wait, move,
//! click and set signals. The server renders each scene's finished frame
//! (its poster); the client resets it and plays it once it comes into view.

use leptos::prelude::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layout {
    Wide,
    Compact,
}

/// Waits `ms` milliseconds on the client; a no-op on the server.
pub async fn sleep(ms: f64) {
    #[cfg(feature = "hydrate")]
    {
        let p = js_sys::Promise::new(&mut |res, _rej| {
            if let Some(w) = web_sys::window() {
                let _ = w.set_timeout_with_callback_and_timeout_and_arguments_0(&res, ms.max(0.0) as i32);
            }
        });
        let _ = wasm_bindgen_futures::JsFuture::from(p).await;
    }
    #[cfg(not(feature = "hydrate"))]
    {
        let _ = ms;
    }
}

/// The handle a script drives: layout, cursor and the stage to measure in.
#[derive(Clone, Copy)]
pub struct Scene {
    pub layout: RwSignal<Layout>,
    cur: RwSignal<(f64, f64)>,
    cur_ms: RwSignal<f64>,
    kind: RwSignal<&'static str>,
    down: RwSignal<bool>,
    ripple: RwSignal<Option<(f64, f64, u32)>>,
    scale: RwSignal<f64>,
    stage: NodeRef<leptos::html::Div>,
    /// Bumped when a newer run starts; an older run stops at its next step
    run: RwSignal<u32>,
}

impl Default for Scene {
    fn default() -> Self {
        Self::new()
    }
}

impl Scene {
    pub fn new() -> Self {
        Self {
            layout: RwSignal::new(Layout::Wide),
            cur: RwSignal::new((0.0, 0.0)),
            cur_ms: RwSignal::new(0.0),
            kind: RwSignal::new("arrow"),
            down: RwSignal::new(false),
            ripple: RwSignal::new(None),
            scale: RwSignal::new(1.0),
            stage: NodeRef::new(),
            run: RwSignal::new(0),
        }
    }

    pub fn wide(&self) -> bool {
        self.layout.get_untracked() == Layout::Wide
    }

    /// Starts a run and returns its token; `alive(token)` turns false once
    /// a newer run has begun or the scene was unmounted.
    pub fn begin(&self) -> u32 {
        let n = self.run.try_get_untracked().unwrap_or(0) + 1;
        self.run.try_set(n);
        n
    }

    pub fn alive(&self, token: u32) -> bool {
        self.run.try_get_untracked() == Some(token)
    }

    pub async fn wait(&self, ms: f64) {
        sleep(ms).await
    }

    /// Puts the cursor somewhere at once (design pixels)
    pub fn place(&self, x: f64, y: f64) {
        self.cur_ms.try_set(0.0);
        self.cur.try_set((x, y));
        self.kind.try_set("arrow");
    }

    /// Glides the cursor to the centre of `[data-target=name]`
    pub async fn move_to(&self, name: &str) {
        let Some((x, y, kind)) = self.find(name) else { return };
        let (x0, y0) = self.cur.try_get_untracked().unwrap_or((0.0, 0.0));
        let ms = (320.0 + (x - x0).hypot(y - y0) * 0.8).min(900.0);
        self.cur_ms.try_set(ms);
        self.cur.try_set((x, y));
        sleep(ms * 0.8).await;
        self.kind.try_set(kind);
        sleep(ms * 0.2).await;
    }

    pub async fn click(&self) {
        let (x, y) = self.cur.try_get_untracked().unwrap_or((0.0, 0.0));
        self.down.try_set(true);
        let k = self.ripple.try_get_untracked().flatten().map_or(0, |r| r.2 + 1);
        self.ripple.try_set(Some((x, y, k)));
        sleep(140.0).await;
        self.down.try_set(false);
        sleep(60.0).await;
    }

    #[cfg(feature = "hydrate")]
    fn find(&self, name: &str) -> Option<(f64, f64, &'static str)> {
        let stage = self.stage.get_untracked()?;
        let el = stage.query_selector(&format!("[data-target='{name}']")).ok()??;
        let s = stage.get_bounding_client_rect();
        let r = el.get_bounding_client_rect();
        let k = self.scale.get_untracked().max(0.01);
        let kind = match el.get_attribute("data-cursor").as_deref() {
            Some("pointer") => "pointer",
            Some("ibeam") => "ibeam",
            _ => "arrow",
        };
        Some(((r.left() - s.left() + r.width() / 2.0) / k, (r.top() - s.top() + r.height() / 2.0) / k, kind))
    }

    #[cfg(not(feature = "hydrate"))]
    fn find(&self, _name: &str) -> Option<(f64, f64, &'static str)> {
        None
    }
}

pub struct Size {
    pub wide: (f64, f64),
    pub compact: (f64, f64),
    /// Host widths below this get the compact design
    pub below: f64,
    /// Where the cursor waits, per layout
    pub rest: [(f64, f64); 2],
}

/// The stage. `run` resets the scene and plays its script; it is called once
/// the stage is a third in view (never under reduced motion, where the
/// server-rendered poster stays).
#[component]
pub fn Stage(class: &'static str, size: Size, scene: Scene, run: Callback<()>, children: ChildrenFn) -> impl IntoView {
    let host = NodeRef::<leptos::html::Div>::new();
    let Size { wide, compact, below, rest } = size;
    let sc = scene;

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        use super::fx;
        let Some(h) = host.get() else { return };
        let mut g = fx::Guard::default();
        let fit = {
            let h = h.clone();
            move || {
                let w = h.client_width() as f64;
                if w <= 0.0 {
                    return;
                }
                let lay = if w < below { Layout::Compact } else { Layout::Wide };
                let dw = if lay == Layout::Wide { wide.0 } else { compact.0 };
                if sc.layout.get_untracked() != lay {
                    sc.layout.set(lay);
                    let r = rest[usize::from(lay == Layout::Compact)];
                    sc.place(r.0, r.1);
                }
                sc.scale.set((w / dw).min(1.0));
            }
        };
        fit();
        sc.place(rest[0].0, rest[0].1);
        if sc.layout.get_untracked() == Layout::Compact {
            sc.place(rest[1].0, rest[1].1);
        }
        let started = std::rc::Rc::new(std::cell::Cell::new(false));
        let still = fx::reduced();
        let el = h.clone();
        fx::on_scroll_frame(
            move || {
                fit();
                if !started.get() && !still && fx::seen(&el) > 0.34 {
                    started.set(true);
                    run.run(());
                }
            },
            &mut g,
        );
        fx::keep(g);
    });

    let dims = move || if sc.layout.get() == Layout::Wide { wide } else { compact };
    view! {
        <div class=format!("ss-host {class}") node_ref=host
            style=move || { let (w, h) = dims(); format!("height:{:.1}px;max-width:{w}px", h * sc.scale.get()) }>
            <div class="ss-stage" node_ref=sc.stage
                data-layout=move || if sc.layout.get() == Layout::Wide { "wide" } else { "compact" }
                style=move || { let (w, h) = dims(); format!("width:{w}px;height:{h}px;transform:scale({:.5})", sc.scale.get()) }>
                {children()}
                <div class="ss-cursor" aria-hidden="true"
                    data-kind=move || sc.kind.get()
                    data-down=move || sc.down.get().then_some("")
                    style=move || { let (x, y) = sc.cur.get(); format!("transform:translate({x:.1}px,{y:.1}px);transition-duration:{:.0}ms", sc.cur_ms.get()) }>
                    <svg class="ss-cursor__arrow" width="22" height="24" viewBox="0 0 22 24"><path d="M3 2.5l14.5 10.2-6.4 1.2 3.6 7-2.6 1.3-3.6-7L3.8 19.6z" fill="#fff" stroke="#111" stroke-width="1.3" stroke-linejoin="round"/></svg>
                    <svg class="ss-cursor__hand" width="24" height="26" viewBox="0 0 24 26"><path d="M9 3.2c0-1 .8-1.7 1.7-1.7s1.7.8 1.7 1.7v7.3l.4-.1V8.6c0-.9.8-1.6 1.7-1.6s1.6.7 1.6 1.6v2.3h.3V9.8c0-.9.7-1.6 1.6-1.6s1.6.7 1.6 1.6v2.1c.2-.6.8-1 1.5-1 .9 0 1.6.7 1.6 1.6v5.2c0 3.9-2.9 6.8-6.8 6.8h-1.6c-2.4 0-4-1.2-5.4-3.2l-3.8-5.4c-.5-.8-.3-1.8.4-2.3.7-.5 1.7-.4 2.3.3L9 15.7z" fill="#fff" stroke="#111" stroke-width="1.2" stroke-linejoin="round"/></svg>
                    <svg class="ss-cursor__beam" width="12" height="22" viewBox="0 0 12 22"><path d="M2 2h3l1 1 1-1h3M6 3v16M2 20h3l1-1 1 1h3" fill="none" stroke="#fff" stroke-width="3.2" stroke-linecap="round"/><path d="M2 2h3l1 1 1-1h3M6 3v16M2 20h3l1-1 1 1h3" fill="none" stroke="#111" stroke-width="1.4" stroke-linecap="round"/></svg>
                </div>
                {move || sc.ripple.get().map(|(x, y, k)| view! { <span class="ss-ripple" data-k=k style=format!("left:{x:.1}px;top:{y:.1}px")></span> })}
            </div>
        </div>
    }
}

/// A browser window: the bar with lights and a pill address, then the body.
#[component]
pub fn Win(#[prop(into)] url: String, class: &'static str, children: Children) -> impl IntoView {
    view! {
        <div class=format!("ss-window {class}")>
            <div class="ss-window__bar">
                <span class="ss-window__lights"><span class="ss-window__dot"></span><span class="ss-window__dot"></span><span class="ss-window__dot"></span></span>
                <span class="ss-window__url">{url}</span>
            </div>
            <div class="ss-window__body">{children()}</div>
        </div>
    }
}

/// A number that rolls to its new value (ease-out) instead of jumping.
#[component]
pub fn Count(
    #[prop(into)] value: Signal<f64>,
    #[prop(default = super::data::fmt_f)] format: fn(f64) -> String,
    #[prop(default = 1200.0)] ms: f64,
    #[prop(optional)] class: &'static str,
) -> impl IntoView {
    let shown = RwSignal::new(value.get_untracked());
    #[cfg(feature = "hydrate")]
    {
        let gen = StoredValue::new(0u32);
        Effect::new(move |prev: Option<f64>| {
            let to = value.get();
            if prev.is_none() {
                shown.set(to);
                return to;
            }
            let from = shown.get_untracked();
            let my = gen.get_value() + 1;
            gen.set_value(my);
            leptos::task::spawn_local(async move {
                let steps = (ms / 16.0).max(1.0) as u32;
                for i in 1..=steps {
                    sleep(16.0).await;
                    if gen.try_get_value() != Some(my) {
                        return;
                    }
                    let t = f64::from(i) / f64::from(steps);
                    let e = 1.0 - (1.0 - t).powi(3);
                    shown.try_set(from + (to - from) * e);
                }
            });
            to
        });
    }
    view! { <span class=format!("ss-count {class}")>{move || format(shown.get())}</span> }
}

/// A grey placeholder line
#[component]
pub fn Bar(w: f64, #[prop(default = 7.0)] h: f64, #[prop(default = 1)] tone: u8) -> impl IntoView {
    view! { <span class="ss-bar" data-tone=tone style=format!("width:{w}px;height:{h}px")></span> }
}
