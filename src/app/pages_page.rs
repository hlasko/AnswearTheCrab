//! Published pages, laid out like the keyword gap: the tracked pages as a
//! list, the open one beside it. One sentence says where the page stands,
//! four numbers back it, a chart shows its best position at every check and
//! a table each phrase's. Orange marks only what needs doing: a page that
//! fell out of the top 100, or one Perplexity does not cite.

use super::*;
use crate::domain::{PageCheck, TrackedPage, MARKETS};

/// A sentence in three parts; the middle one, when there is one, is what
/// needs doing and is set in orange
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Sentence {
    pub pre: String,
    pub hot: String,
    pub post: String,
}

fn plain(s: impl Into<String>) -> Sentence {
    Sentence { pre: s.into(), ..Default::default() }
}

/// "on Oct 27", or the age when the day is not known
fn when(c: &PageCheck) -> String {
    if c.day.is_empty() {
        c.checked_at.clone()
    } else {
        format!("on {}", c.day)
    }
}

/// The check at which a page fell out of the top 100, and its best position
/// at the check before. None unless it ranked once and does not now
pub(super) fn drop_point(p: &TrackedPage) -> Option<(&PageCheck, i32)> {
    p.latest()?.best_rank.is_none().then_some(())?;
    let i = p.checks.iter().position(|c| c.best_rank.is_some())?;
    let fell = p.checks.get(i.checked_sub(1)?)?;
    Some((fell, p.checks.get(i)?.best_rank?))
}

pub(super) fn sentence(p: &TrackedPage) -> Sentence {
    let Some(last) = p.latest() else {
        return plain("Not checked yet. Check now to see where it ranks and whether Perplexity cites it.");
    };
    if let Some((fell, prev)) = drop_point(p) {
        let tail = match last.cited {
            Some(true) => " Perplexity still cites it.",
            Some(false) => " Perplexity does not cite it either.",
            None => "",
        };
        return Sentence { pre: String::new(), hot: "Dropped out of the top 100".into(), post: format!(" {}, from #{prev}.{tail}", when(fell)) };
    }
    match (last.best_rank, last.cited) {
        (None, Some(true)) => plain("Not in the top 100 yet, but Perplexity already cites it."),
        (None, Some(false)) => plain("Not in the top 100 for any tracked phrase yet, and Perplexity does not cite it."),
        (None, None) => plain("Not in the top 100 for any tracked phrase yet."),
        (Some(r), Some(false)) if r <= 10 => Sentence { pre: format!("On page one at #{r}, but "), hot: "Perplexity does not cite it".into(), post: ". Found, not quoted.".into() },
        (Some(r), Some(true)) if r <= 10 => plain(format!("On page one at #{r}, and Perplexity cites it.")),
        (Some(r), None) if r <= 10 => plain(format!("On page one at #{r}.")),
        (Some(r), Some(true)) => plain(format!("At #{r}, and Perplexity cites it all the same.")),
        (Some(r), _) => plain(format!("At #{r}. Ranking comes first here: page one ends at #10.")),
    }
}

/// One phrase at the last check, against the checks before
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PhraseRow {
    pub phrase: String,
    pub now: Option<i32>,
    pub best: Option<i32>,
    /// Ranked at some earlier check and not now
    pub out: bool,
    pub change: String,
}

pub(super) fn phrase_rows(p: &TrackedPage) -> Vec<PhraseRow> {
    let Some(last) = p.latest() else { return Vec::new() };
    let rank_at = |c: &PageCheck, ph: &str| c.ranks.iter().find(|r| r.phrase == ph).and_then(|r| r.rank);
    last.ranks
        .iter()
        .map(|r| {
            let ph = r.phrase.as_str();
            let best = p.checks.iter().filter_map(|c| rank_at(c, ph)).min();
            let first_ranked = p.checks.iter().position(|c| rank_at(c, ph).is_some());
            let prev = p.checks.get(1).map(|c| rank_at(c, ph));
            let out = r.rank.is_none() && best.is_some();
            let change = match (r.rank, prev) {
                (Some(n), Some(Some(b))) => match b - n {
                    0 => "–".to_string(),
                    d if d > 0 => format!("▲ {d}"),
                    d => format!("▼ {}", -d),
                },
                (Some(_), Some(None)) => "new in the top 100".to_string(),
                (None, _) if out => first_ranked
                    .and_then(|i| i.checked_sub(1))
                    .and_then(|i| p.checks.get(i))
                    .map(|c| if c.day.is_empty() { format!("out {}", c.checked_at) } else { format!("out since {}", c.day) })
                    .unwrap_or_else(|| "–".into()),
                _ => "–".to_string(),
            };
            PhraseRow { phrase: r.phrase.clone(), now: r.rank, best, out, change }
        })
        .collect()
}

/// Where a check sits on the chart: x across, y down by position, the
/// lane under #100 for "out"
const W: f64 = 800.0;
const X0: f64 = 100.0;
const X1: f64 = 780.0;
const OUT_Y: f64 = 142.0;

fn y_of(rank: i32) -> f64 {
    8.0 + f64::from(rank.clamp(1, 100) - 1) * 106.0 / 99.0
}

/// Best position at each check, oldest first, as an SVG drawn on the server
#[component]
fn PositionChart(checks: Vec<PageCheck>) -> impl IntoView {
    let n = checks.len();
    let step = if n > 1 { (X1 - X0) / (n - 1) as f64 } else { 0.0 };
    let pts: Vec<(f64, f64, &PageCheck)> = checks
        .iter()
        .enumerate()
        .map(|(i, c)| (X0 + step * i as f64, c.best_rank.map_or(OUT_Y, y_of), c))
        .collect();
    // Every date fits up to eight checks; past that every few, and the last
    let every = n.div_ceil(8).max(1);
    let segs = pts.windows(2).map(|w| {
        let (a, b) = (&w[0], &w[1]);
        let k = match (a.2.best_rank.is_some(), b.2.best_rank.is_some()) {
            (true, true) => "pg-ln",
            (true, false) => "pg-ln pg-ln--drop",
            (false, true) => "pg-ln pg-ln--back",
            (false, false) => "pg-ln pg-ln--out",
        };
        view! { <line class=k x1=format!("{:.1}", a.0) y1=format!("{:.1}", a.1) x2=format!("{:.1}", b.0) y2=format!("{:.1}", b.1)/> }
    }).collect_view();
    let mut last_label = None;
    let labels = pts.iter().filter_map(|(x, y, c)| {
        let r = c.best_rank?;
        if last_label == Some(r) {
            return None;
        }
        last_label = Some(r);
        Some(view! { <text class="pg-v" x=format!("{:.1}", x + 8.0) y=format!("{:.1}", y + 16.0)>{format!("#{r}")}</text> })
    }).collect_view();
    let dots = pts.iter().map(|(x, y, c)| {
        let tip = format!(
            "{} · {} · {}",
            if c.day.is_empty() { c.checked_at.clone() } else { c.day.clone() },
            c.best_rank.map(|r| format!("#{r}")).unwrap_or_else(|| "not in the top 100".into()),
            match c.cited { Some(true) => "cited", Some(false) => "not cited", None => "citation not checked" }
        );
        view! {
            <circle class=if c.best_rank.is_some() { "pg-pt" } else { "pg-pt pg-pt--out" } cx=format!("{x:.1}") cy=format!("{y:.1}") r="4">
                <title>{tip}</title>
            </circle>
        }
    }).collect_view();
    // A day shown once: several checks on one day share its label
    let mut last_day = String::new();
    let dates = pts.iter().enumerate().filter(|(i, _)| i % every == 0 || *i + 1 == n).filter(|(_, (_, _, c))| {
        let d = if c.day.is_empty() { c.checked_at.clone() } else { c.day.clone() };
        let fresh = d != last_day;
        last_day = d;
        fresh
    }).collect::<Vec<_>>().into_iter().map(|(i, (x, _, c))| {
        let anchor = if i == 0 { "start" } else if i + 1 == n { "end" } else { "middle" };
        let edge = if i == 0 { "pg-d pg-d--first" } else if i + 1 == n { "pg-d pg-d--last" } else { "pg-d" };
        let x = if i == 0 { x - 16.0 } else if i + 1 == n { x + 16.0 } else { *x };
        view! { <text class=edge x=format!("{x:.1}") y="166" text-anchor=anchor>{if c.day.is_empty() { c.checked_at.clone() } else { c.day.clone() }}</text> }
    }).collect_view();
    let any_out = checks.iter().any(|c| c.best_rank.is_none());

    view! {
        <svg class="pg-svg" viewBox=format!("0 0 {W} 172") role="img" aria-label="Best position at each check">
            <rect class="pg-band" x="84" y="4" width=format!("{}", W - 84.0) height="16"/>
            <line class="pg-grid" x1="84" x2=format!("{W}") y1=format!("{:.1}", y_of(50)) y2=format!("{:.1}", y_of(50))/>
            <line class="pg-grid" x1="84" x2=format!("{W}") y1=format!("{:.1}", y_of(100)) y2=format!("{:.1}", y_of(100))/>
            <text class="pg-ax" x="0" y="16">"top 10"</text>
            <text class="pg-ax pg-ax--mid" x="0" y=format!("{:.1}", y_of(50) + 4.0)>"#50"</text>
            <text class="pg-ax pg-ax--mid" x="0" y=format!("{:.1}", y_of(100) + 4.0)>"#100"</text>
            {any_out.then(|| view! {
                <line class="pg-grid pg-grid--out" x1="84" x2=format!("{W}") y1=format!("{OUT_Y}") y2=format!("{OUT_Y}")/>
                <text class="pg-ax pg-ax--out" x="0" y=format!("{}", OUT_Y + 4.0)>"out"</text>
            })}
            {segs}
            {dots}
            {labels}
            {dates}
        </svg>
    }
}

#[component]
pub(super) fn PagesPage() -> impl IntoView {
    let track = ServerAction::<TrackPage>::new();
    let check = ServerAction::<CheckTrackedPage>::new();
    let toggle = ServerAction::<UntrackPage>::new();
    let pages = Resource::new(
        move || (track.version().get(), check.version().get(), toggle.version().get()),
        |_| list_tracked_pages(),
    );
    let picked = RwSignal::new(None::<String>);
    let adding = RwSignal::new(false);
    let reading = RwSignal::new(false);
    let market = RwSignal::new("pl-pl".to_string());

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        if let Some(m) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item("atp.market").ok().flatten()) {
            market.set(m);
        }
    });
    // A page just added opens, and the form folds away
    Effect::new(move |_| {
        if let Some(Ok(id)) = track.value().get() {
            picked.set(Some(id));
            adding.set(false);
        }
    });
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        use wasm_bindgen::{closure::Closure, JsCast};
        if !reading.get() {
            return;
        }
        let Some(win) = web_sys::window() else { return };
        let cb = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
            if e.key() == "Escape" {
                reading.set(false);
            }
        });
        let _ = win.add_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
        let cb = send_wrapper::SendWrapper::new(cb);
        on_cleanup(move || {
            if let Some(win) = web_sys::window() {
                let _ = win.remove_event_listener_with_callback("keydown", cb.as_ref().unchecked_ref());
            }
            drop(cb);
        });
    });
    // Nothing tracked yet: the form is the page. Set from an effect, since
    // the resource is only read inside the Transition
    let none = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(Ok(l)) = pages.get() {
            none.set(l.is_empty());
        }
    });

    view! {
        <div class="gp pg">
            <header class="pg-head">
                <div class="gp-head">
                    <h1>"Published pages"</h1>
                    <span class="bf-k">"Where each page ranks for the phrases it was written for, and whether Perplexity cites it. Checked weekly, about $0.02 a check."</span>
                </div>
                <div class="pg-head__r">
                    <button type="button" class="bf-btn" on:click=move |_| reading.set(true)>"AI reading"</button>
                    <button type="button" class=move || if adding.get() { "bf-btn" } else { "bf-btn bf-btn--primary" } aria-expanded=move || adding.get().to_string()
                        on:click=move |_| adding.update(|a| *a = !*a)>
                        {move || if adding.get() { "Close" } else { "+ Track a page" }}
                    </button>
                </div>
            </header>

            <Show when=move || adding.get() || none.get()>
                <ActionForm action=track attr:class="bf-card pg-form">
                    <div class="pg-form__row">
                        <label class="pg-f pg-f--url"><span>"Page URL"</span>
                            <input type="url" name="url" class="bf-in" placeholder="https://yoursite.pl/the-article" autocomplete="off" required/></label>
                        <label class="pg-f"><span>"Topic it was written for"</span>
                            <input type="text" name="topic" class="bf-in" placeholder="kredyt hipoteczny" autocomplete="off" required/></label>
                    </div>
                    <label class="pg-f"><span>"Phrases to check " <small>"one per line; the topic is used if empty"</small></span>
                        <textarea name="phrases" class="bf-in pg-ta" rows="2" placeholder="ranking kredytów hipotecznych"></textarea></label>
                    <div class="pg-form__row pg-form__foot">
                        <select name="market" class="rs-market" aria-label="Market"
                            prop:value=move || market.get()
                            on:change=move |e| {
                                let v = event_target_value(&e);
                                #[cfg(feature = "hydrate")]
                                if let Some(st) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
                                    let _ = st.set_item("atp.market", &v);
                                }
                                market.set(v)
                            }>
                            {MARKETS.iter().map(|m| view! {
                                <option value=format!("{}-{}", m.language, m.country)>{m.label}</option>
                            }).collect_view()}
                        </select>
                        <button type="submit" class="bf-btn bf-btn--primary gp-go" disabled=move || track.pending().get()>
                            {move || if track.pending().get() { "Adding..." } else { "Track this page" }}
                        </button>
                    </div>
                    {move || track.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}
                </ActionForm>
            </Show>
            {move || check.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}

            <Transition fallback=|| ()>
                {move || pages.get().map(|res| match res {
                    Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                    Ok(list) if list.is_empty() => view! {
                        <p class="bf-card bf-empty gp-empty">"No pages tracked yet. Add one after you publish."</p>
                    }.into_any(),
                    Ok(list) => {
                        let all = StoredValue::new(list);
                        let current = move || {
                            let id = picked.get();
                            all.with_value(|l| id.and_then(|id| l.iter().find(|p| p.id == id).cloned()).or_else(|| l.first().cloned()))
                        };
                        view! {
                            <div class="gp-md">
                                <nav class="bf-card gp-runs" aria-label="Tracked pages">
                                    <h3>"Tracked pages"</h3>
                                    {all.with_value(|l| l.clone()).into_iter().map(|p| {
                                        let id = p.id.clone();
                                        let id2 = p.id.clone();
                                        let (v, hot) = match p.latest() {
                                            None => ("new".to_string(), false),
                                            Some(c) => match c.best_rank {
                                                Some(r) => (format!("#{r}"), false),
                                                None => if drop_point(&p).is_some() { ("out".to_string(), true) } else { ("–".to_string(), false) },
                                            },
                                        };
                                        let meta = format!("{}{}", host_path(&p.url), if p.enabled { "" } else { " · paused" });
                                        view! {
                                            <button type="button" class="gp-run pg-run" data-zero=(!p.enabled).then_some("")
                                                aria-current=move || (current().map(|c| c.id) == Some(id.clone())).then_some("true")
                                                on:click=move |_| picked.set(Some(id2.clone()))>
                                                <b title=p.topic.clone()>{p.topic.clone()}</b>
                                                <span class="gp-run__v" data-hot=hot.then_some("")>{v}</span>
                                                <span title=p.url.clone()>{meta}</span>
                                            </button>
                                        }
                                    }).collect_view()}
                                </nav>
                                {move || current().map(|p| view! { <PageDetail page=p check=check toggle=toggle/> })}
                            </div>
                        }.into_any()
                    }
                })}
            </Transition>

            <Show when=move || reading.get()>
                <div class="bf-scrim" on:click=move |_| reading.set(false)></div>
                <aside class="bf-drawer" role="dialog" aria-modal="true" aria-label="AI reading">
                    <div class="bf-drawer__h">
                        <div class="bf-drawer__top"><span class="bf-k">"AI reading · from every tracked page"</span>
                            <button type="button" class="bf-x" aria-label="Close" on:click=move |_| reading.set(false)>"×"</button></div>
                        <h2>"What the checks say"</h2>
                    </div>
                    <div class="bf-drawer__b rv-readings">
                        <Summarise kind="pages"/>
                    </div>
                </aside>
            </Show>
        </div>
    }
}

/// "bankier.pl/smart/kredyty-hipoteczne", without scheme, www or the slash
fn host_path(url: &str) -> String {
    url.trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_start_matches("www.")
        .trim_end_matches('/')
        .to_string()
}

#[component]
fn PageDetail(page: TrackedPage, check: ServerAction<CheckTrackedPage>, toggle: ServerAction<UntrackPage>) -> impl IntoView {
    let p = page;
    let s = sentence(&p);
    let last = p.latest().cloned();
    let fell = drop_point(&p).map(|(c, r)| (when(c), r));
    let n = p.checks.len();
    let kicker = format!(
        "{} · {} · {}",
        p.country.to_uppercase(),
        last.as_ref().map(|c| format!("checked {}", c.checked_at)).unwrap_or_else(|| "never checked".into()),
        if p.enabled { "weekly" } else { "paused" }
    );

    // Position now
    let (now_v, now_hot, now_sub) = match (last.as_ref().and_then(|c| c.best_rank), &fell) {
        (Some(r), _) => (
            format!("#{r}"),
            false,
            match p.movement() {
                Some(m) if m < 0 => format!("▲ {} since the check before", -m),
                Some(m) if m > 0 => format!("▼ {m} since the check before"),
                _ => if r <= 10 { "on page one".into() } else { "of the top 100".into() },
            },
        ),
        (None, Some((w, r))) => ("out".into(), true, format!("was #{r}, fell out {w}")),
        (None, None) => ("–".into(), false, if last.is_some() { "not in the top 100".into() } else { "not checked yet".into() }),
    };
    // Best ever, and the first check that reached it
    let best = p.checks.iter().filter_map(|c| c.best_rank).min();
    let best_sub = best
        .and_then(|b| p.checks.iter().rev().find(|c| c.best_rank == Some(b)))
        .map(|c| if c.day.is_empty() { format!("first {}", c.checked_at) } else { format!("first on {}", c.day) })
        .unwrap_or_else(|| "never in the top 100".into());
    let asked = p.checks.iter().filter(|c| c.cited.is_some()).count();
    let cited = p.checks.iter().filter(|c| c.cited == Some(true)).count();
    let cited_now = last.as_ref().and_then(|c| c.cited);
    let rows = phrase_rows(&p);
    let top = rows.iter().filter(|r| r.now.is_some_and(|n| n <= 10)).count();
    let ranked = rows.iter().filter(|r| r.now.is_some()).count();
    let phr_sub = match (rows.len(), ranked, top) {
        (0, _, _) => "none checked yet".to_string(),
        (_, 0, _) => if rows.len() == 1 { "out of the top 100".into() } else { "all out of the top 100".into() },
        (_, _, 0) => format!("{ranked} in the top 100"),
        (_, _, t) => format!("{t} on page one"),
    };
    let history: Vec<PageCheck> = p.checks.iter().rev().cloned().collect();
    let id = p.id.clone();
    let id2 = p.id.clone();
    let enabled = p.enabled;

    view! {
        <div class="gp-det">
            <section class="bf-card pg-vd">
                <span class="bf-k pg-vd__k">{kicker}" · "<a href=p.url.clone() target="_blank" rel="noreferrer">{host_path(&p.url)}" ↗"</a></span>
                <p>{s.pre}{(!s.hot.is_empty()).then(|| view! { <em>{s.hot}</em> })}{s.post}</p>
                <div class="pg-vd__acts">
                    <ActionForm action=toggle attr:class="pg-inline">
                        <input type="hidden" name="page_id" value=id2/>
                        <button type="submit" class="bf-btn pg-watch" data-on=enabled.then_some("")
                            title=if enabled { "Checked every week. Click to pause" } else { "Paused. Click to check every week again" }>
                            <i></i>{if enabled { "Weekly" } else { "Paused" }}
                        </button>
                    </ActionForm>
                    <ActionForm action=check attr:class="pg-inline">
                        <input type="hidden" name="page_id" value=id/>
                        <button type="submit" class="bf-btn" disabled=move || check.pending().get()>
                            {move || if check.pending().get() { "Checking..." } else { "Check now" }}
                        </button>
                    </ActionForm>
                </div>
            </section>

            <section class="bf-card pg-nums">
                <div><span>"Position now"</span><b data-hot=now_hot.then_some("")>{now_v}</b><span>{now_sub}</span></div>
                <div><span>"Best ever"</span><b>{best.map(|b| format!("#{b}")).unwrap_or_else(|| "–".into())}</b><span>{best_sub}</span></div>
                <div><span>"Cited by Perplexity"</span>
                    <b data-hot=(cited_now == Some(false)).then_some("")>{if asked == 0 { "–".to_string() } else { format!("{cited} of {asked}") }}</b>
                    <span>{match cited_now { Some(true) => "checks, cited now", Some(false) => "checks, not cited now", None => "checks" }}</span></div>
                <div><span>"Phrases"</span><b>{rows.len()}</b><span>{phr_sub}</span></div>
            </section>

            {(n > 1).then(|| view! {
                <section class="bf-card pg-chart">
                    <h3>"Best position at each check" <span>{format!("{n} checks")}</span></h3>
                    <PositionChart checks=history/>
                </section>
            })}

            {(!rows.is_empty()).then(|| view! {
                <section class="bf-card pg-phr">
                    <h3>"Phrases" <span>"at the last check"</span></h3>
                    <div class="pg-pr pg-pr--h"><span>"Phrase"</span><span class="pg-n">"Now"</span><span class="pg-n">"Best"</span><span class="pg-n pg-ch">"Change"</span></div>
                    {rows.into_iter().map(|r| view! {
                        <div class="pg-pr">
                            <span class="pg-pr__t">{r.phrase}</span>
                            <span class="pg-n" data-hot=r.out.then_some("") data-dim=(r.now.is_none() && !r.out).then_some("")>
                                {match r.now { Some(n) => format!("#{n}"), None if r.out => "out".into(), None => "not in 100".into() }}
                            </span>
                            <span class="pg-n">{r.best.map(|b| format!("#{b}")).unwrap_or_else(|| "–".into())}</span>
                            <span class="pg-n pg-ch">{r.change}</span>
                        </div>
                    }).collect_view()}
                </section>
            })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::PhraseRank;

    fn chk(best: Option<i32>, cited: Option<bool>, day: &str, ranks: &[(&str, Option<i32>)]) -> PageCheck {
        PageCheck {
            best_rank: best,
            ranks: ranks.iter().map(|(p, r)| PhraseRank { phrase: p.to_string(), rank: *r }).collect(),
            cited,
            checked_at: String::new(),
            day: day.into(),
        }
    }

    fn page(checks: Vec<PageCheck>) -> TrackedPage {
        TrackedPage {
            id: "1".into(),
            url: "https://www.bankier.pl/smart/kredyty/".into(),
            topic: "kredyt".into(),
            language: "pl".into(),
            country: "pl".into(),
            phrases: vec![],
            enabled: true,
            checks,
            created_at: String::new(),
        }
    }

    #[test]
    fn a_dropped_page_says_when_and_from_where() {
        // Newest first: out twice, then #3, then #2
        let p = page(vec![
            chk(None, Some(true), "Nov 6", &[("a", None)]),
            chk(None, Some(true), "Oct 27", &[("a", None)]),
            chk(Some(3), Some(true), "Oct 20", &[("a", Some(3))]),
            chk(Some(2), Some(true), "Oct 2", &[("a", Some(2))]),
        ]);
        let s = sentence(&p);
        assert_eq!(s.hot, "Dropped out of the top 100");
        assert_eq!(s.post, " on Oct 27, from #3. Perplexity still cites it.");
        let rows = phrase_rows(&p);
        assert!(rows[0].out);
        assert_eq!(rows[0].best, Some(2));
        assert_eq!(rows[0].change, "out since Oct 27");
    }

    #[test]
    fn page_one_without_a_citation_is_the_orange_part() {
        let p = page(vec![chk(Some(4), Some(false), "Nov 6", &[("a", Some(4)), ("b", None)])]);
        let s = sentence(&p);
        assert_eq!(s.hot, "Perplexity does not cite it");
        assert!(drop_point(&p).is_none());
        let rows = phrase_rows(&p);
        assert!(!rows[1].out);
        assert_eq!(rows[1].change, "–");
    }

    #[test]
    fn movement_reads_as_arrows() {
        let p = page(vec![
            chk(Some(4), None, "Nov 6", &[("a", Some(4)), ("b", Some(20))]),
            chk(Some(7), None, "Oct 30", &[("a", Some(7)), ("b", Some(14))]),
        ]);
        let rows = phrase_rows(&p);
        assert_eq!(rows[0].change, "▲ 3");
        assert_eq!(rows[1].change, "▼ 6");
        assert_eq!(host_path(&p.url), "bankier.pl/smart/kredyty");
    }
}
