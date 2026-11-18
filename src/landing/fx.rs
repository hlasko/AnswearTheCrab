//! Browser plumbing for the landing: listeners that clean up with their
//! owner, a once-per-frame scroll hook, section progress, media queries and
//! storage. Client only; the server render never touches any of it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{Element, EventTarget, HtmlElement, Window};

pub fn win() -> Option<Window> {
    web_sys::window()
}

pub fn doc() -> Option<web_sys::Document> {
    win().and_then(|w| w.document())
}

pub fn inner_h() -> f64 {
    win().and_then(|w| w.inner_height().ok()).and_then(|v| v.as_f64()).unwrap_or(800.0)
}

/// Things to undo when the owner goes away: listeners, loops.
#[derive(Default)]
pub struct Guard(Vec<Box<dyn FnOnce()>>);

impl Guard {
    pub fn add(&mut self, f: impl FnOnce() + 'static) {
        self.0.push(Box::new(f));
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        for f in self.0.drain(..) {
            f();
        }
    }
}

/// Hand a guard to the current reactive owner, so it runs on cleanup.
pub fn keep(g: Guard) {
    let w = send_wrapper::SendWrapper::new(g);
    leptos::prelude::on_cleanup(move || drop(w));
}

pub fn listen(target: &EventTarget, ev: &'static str, f: impl FnMut(web_sys::Event) + 'static, g: &mut Guard) {
    let cb = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(ev, cb.as_ref().unchecked_ref());
    let t = target.clone();
    g.add(move || {
        let _ = t.remove_event_listener_with_callback(ev, cb.as_ref().unchecked_ref());
        drop(cb);
    });
}

pub fn raf(f: &Closure<dyn FnMut(f64)>) {
    if let Some(w) = win() {
        let _ = w.request_animation_frame(f.as_ref().unchecked_ref());
    }
}

/// Calls `f` now and then at most once per frame after any scroll or resize.
pub fn on_scroll_frame(f: impl FnMut() + 'static, g: &mut Guard) {
    let f = Rc::new(RefCell::new(f));
    let pending = Rc::new(Cell::new(false));
    let alive = Rc::new(Cell::new(true));
    let tick = {
        let (f, pending, alive) = (f.clone(), pending.clone(), alive.clone());
        Rc::new(Closure::<dyn FnMut(f64)>::new(move |_t: f64| {
            pending.set(false);
            if alive.get() {
                if let Ok(mut f) = f.try_borrow_mut() {
                    f();
                }
            }
        }))
    };
    let on = {
        let (tick, pending) = (tick.clone(), pending.clone());
        move |_e: web_sys::Event| {
            if !pending.get() {
                pending.set(true);
                raf(&tick);
            }
        }
    };
    if let Ok(mut f) = f.try_borrow_mut() {
        f();
    }
    if let Some(w) = win() {
        let t: EventTarget = w.into();
        listen(&t, "scroll", on.clone(), g);
        listen(&t, "resize", on, g);
    }
    // A frame may still be queued; the closure stays alive, the flag stops it
    g.add(move || {
        alive.set(false);
        std::mem::forget(tick);
    });
}

/// Progress of a tall section through its sticky run, 0..1
pub fn progress(el: &Element) -> f64 {
    let r = el.get_bounding_client_rect();
    let run = (r.height() - inner_h()).max(1.0);
    (-r.top() / run).clamp(0.0, 1.0)
}

/// 0 as the element's top enters the bottom edge, 1 as its bottom leaves the top
pub fn pass(el: &Element) -> f64 {
    let r = el.get_bounding_client_rect();
    let ih = inner_h();
    ((ih - r.top()) / (ih + r.height())).clamp(0.0, 1.0)
}

/// Share of the element inside the viewport, 0..1 of its own height
pub fn seen(el: &Element) -> f64 {
    let r = el.get_bounding_client_rect();
    let ih = inner_h();
    let vis = (r.bottom().min(ih) - r.top().max(0.0)).max(0.0);
    if r.height() <= 0.0 {
        0.0
    } else {
        vis / r.height().min(ih)
    }
}

pub fn set_var(el: &Element, name: &str, v: f64) {
    if let Some(h) = el.dyn_ref::<HtmlElement>() {
        let _ = h.style().set_property(name, &format!("{v:.4}"));
    }
}

pub fn media(q: &str) -> bool {
    win().and_then(|w| w.match_media(q).ok().flatten()).is_some_and(|m| m.matches())
}

pub fn reduced() -> bool {
    media("(prefers-reduced-motion: reduce)")
}

pub fn store_get(k: &str) -> Option<String> {
    win().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item(k).ok().flatten())
}

pub fn store_set(k: &str, v: &str) {
    if let Some(s) = win().and_then(|w| w.local_storage().ok().flatten()) {
        let _ = s.set_item(k, v);
    }
}

pub fn query_param(k: &str) -> Option<String> {
    let search = win()?.location().search().ok()?;
    web_sys::UrlSearchParams::new_with_str(&search).ok()?.get(k)
}

/// Marks [data-reveal] elements as seen once they come into view
pub fn reveal(g: &mut Guard) {
    on_scroll_frame(
        || {
            let Some(d) = doc() else { return };
            let Ok(list) = d.query_selector_all("[data-reveal]:not([data-seen])") else { return };
            let ih = inner_h();
            for i in 0..list.length() {
                if let Some(el) = list.item(i).and_then(|n| n.dyn_into::<Element>().ok()) {
                    if el.get_bounding_client_rect().top() < ih * 0.88 {
                        let _ = el.set_attribute("data-seen", "");
                    }
                }
            }
        },
        g,
    );
}
