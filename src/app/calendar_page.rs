//! Calendar: articles on the days they go out. Drag an article from the
//! unscheduled list, or from one day to another, to set its date. A dashed
//! entry is the best day for a topic that has a season: seven weeks before
//! its searches peak, which leaves Google time to rank it.

use super::articles_page::{list_articles, update_article, ArticleItem};
use super::*;

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

fn ymd(d: &str) -> Option<(i32, u32, u32)> {
    let mut p = d.split('-');
    Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?))
}

fn days_in(y: i32, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// 0 Monday … 6 Sunday
fn weekday(y: i32, m: u32, d: u32) -> u32 {
    const T: [i32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
    let y = if m < 3 { y - 1 } else { y };
    let w = (y + y / 4 - y / 100 + y / 400 + T[(m - 1) as usize] + d as i32).rem_euclid(7);
    ((w + 6) % 7) as u32
}

#[component]
pub(super) fn CalendarPage() -> impl IntoView {
    let tick = RwSignal::new(0u32);
    let data = Resource::new(move || tick.get(), |_| list_articles());
    // the month on screen; set from the server's today on first load
    let ym = RwSignal::new(None::<(i32, u32)>);
    let dragging = RwSignal::new(None::<String>);
    let err = RwSignal::new(None::<String>);
    let schedule = move |id: String, date: String| {
        leptos::task::spawn_local(async move {
            match update_article(id, None, None, Some(date)).await {
                Ok(()) => { err.set(None); tick.update(|t| *t += 1); }
                Err(e) => err.set(Some(plain_error(&e))),
            }
        });
    };
    let step = move |by: i32| ym.update(|v| if let Some((y, m)) = v {
        let n = *y * 12 + *m as i32 - 1 + by;
        *v = Some((n.div_euclid(12), (n.rem_euclid(12) + 1) as u32));
    });

    view! {
        <div class="cl">
            <Transition fallback=|| view! { <p class="bf-k">"Loading…"</p> }>
                {move || data.get().map(|r| match r {
                    Err(e) => view! { <p class="error">{plain_error(&e)}</p> }.into_any(),
                    Ok(o) => {
                        let today = ymd(&o.today).unwrap_or((2026, 1, 1));
                        if ym.get_untracked().is_none() { ym.set(Some((today.0, today.1))); }
                        let can = o.can_write;
                        let o_today = StoredValue::new(o.today.clone());
                        let items = StoredValue::new(o.items);
                        view! {
                            <header class="gp-head cl-head">
                                <div>
                                    <h1>{move || ym.get().map(|(y, m)| format!("{} {y}", MONTHS[(m - 1) as usize])).unwrap_or_default()}</h1>
                                    <span class="bf-k">"Drag an article onto a day to schedule it. Dashed: the best day for a seasonal topic, seven weeks before its peak."</span>
                                </div>
                                <div class="cl-nav">
                                    <button type="button" class="bf-btn" aria-label="Previous month" on:click=move |_| step(-1)>"‹"</button>
                                    <button type="button" class="bf-btn" on:click=move |_| ym.set(Some((today.0, today.1)))>"Today"</button>
                                    <button type="button" class="bf-btn" aria-label="Next month" on:click=move |_| step(1)>"›"</button>
                                </div>
                            </header>
                            {move || err.get().map(|e| view! { <p class="error">{e}</p> })}
                            <div class="cl-g">
                                <section class="bf-card cl-cal">
                                    {["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].map(|d| view! { <div class="cl-dh">{d}</div> }).collect_view()}
                                    {move || {
                                        let Some((y, m)) = ym.get() else { return ().into_any() };
                                        let lead = weekday(y, m, 1) as i32;
                                        let n = days_in(y, m) as i32;
                                        let cells = ((lead + n + 6) / 7) * 7;
                                        (0..cells).map(|c| {
                                            let d = c - lead + 1;
                                            if d < 1 || d > n {
                                                return view! { <div class="cl-d" data-out=""></div> }.into_any();
                                            }
                                            let date = format!("{y:04}-{m:02}-{d:02}");
                                            let is_today = (y, m, d as u32) == today;
                                            let past = (y, m, d as u32) < today;
                                            let on_day: Vec<ArticleItem> = items.with_value(|v| v.iter().filter(|a| a.publish_at.as_deref() == Some(date.as_str())).cloned().collect());
                                            let best: Vec<ArticleItem> = items.with_value(|v| v.iter().filter(|a| a.publish_at.is_none() && a.status != "published" && a.suggest.as_deref() == Some(date.as_str())).cloned().collect());
                                            let date_drop = date.clone();
                                            view! {
                                                <div class="cl-d" data-today=is_today.then_some("") data-past=past.then_some("")
                                                    data-drop=move || dragging.get().is_some().then_some("")
                                                    on:dragover=move |e| { if can { e.prevent_default(); } }
                                                    on:drop=move |e| {
                                                        e.prevent_default();
                                                        if let Some(id) = dragging.get_untracked() { schedule(id, date_drop.clone()); }
                                                        dragging.set(None);
                                                    }>
                                                    <b>{d}</b>
                                                    {on_day.into_iter().map(|a| {
                                                        let id = a.id.clone();
                                                        let movable = can && a.status != "published";
                                                        view! {
                                                            <a class="cl-ev" data-s=a.status.clone() href=a.brief_id.clone().map(|b| format!("/brief/{b}")).unwrap_or_default()
                                                                title=a.title.clone() draggable=if movable { "true" } else { "false" }
                                                                on:dragstart=move |_| dragging.set(Some(id.clone())) on:dragend=move |_| dragging.set(None)>
                                                                <i></i>{a.title.clone()}
                                                            </a>
                                                        }
                                                    }).collect_view()}
                                                    {best.into_iter().map(|a| {
                                                        let (id, dt) = (a.id.clone(), date.clone());
                                                        view! {
                                                            <button type="button" class="cl-ev" data-best="" disabled=!can
                                                                title=format!("{}: searches peak in {}. Click to schedule it here.", a.title, a.peak.clone().unwrap_or_default())
                                                                on:click=move |_| schedule(id.clone(), dt.clone())>
                                                                {format!("best day · {}", a.title)}
                                                            </button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }.into_any()
                                        }).collect_view().into_any()
                                    }}
                                </section>
                                <aside class="cl-side">
                                    <section class="bf-card cl-box">
                                        <h4>"Not scheduled" <span>"drag onto a day"</span></h4>
                                        <ul class="cl-uns"
                                            on:dragover=move |e| { if can { e.prevent_default(); } }
                                            on:drop=move |e| { e.prevent_default(); if let Some(id) = dragging.get_untracked() { schedule(id, String::new()); } dragging.set(None); }>
                                            {move || {
                                                let mut v: Vec<ArticleItem> = items.with_value(|v| v.iter().filter(|a| a.publish_at.is_none() && a.status != "published").cloned().collect());
                                                // written first, then by the soonest best day
                                                v.sort_by_key(|a| (a.status == "idea", a.suggest.clone().unwrap_or_else(|| "9999".into())));
                                                let n = v.len();
                                                view! {
                                                    {v.into_iter().take(14).map(|a| {
                                                        let id = a.id.clone();
                                                        view! {
                                                            <li draggable=if can { "true" } else { "false" } on:dragstart=move |_| dragging.set(Some(id.clone())) on:dragend=move |_| dragging.set(None)>
                                                                <span class="cl-dot" data-s=a.status.clone()></span>
                                                                <span><b>{a.title.clone()}</b>
                                                                    <small>{match (&a.peak, &a.suggest) {
                                                                        (Some(p), Some(s)) if *s <= o_today.get_value() => format!("peaks in {p} · publish now"),
                                                                        (Some(p), Some(s)) => format!("peaks in {p} · best by {}", short(s)),
                                                                        _ => a.author.clone().unwrap_or_else(|| "no season".into()),
                                                                    }}</small></span>
                                                            </li>
                                                        }
                                                    }).collect_view()}
                                                    {(n > 14).then(|| view! { <li class="bf-k">{format!("+{} more in Articles", n - 14)}</li> })}
                                                    {(n == 0).then(|| view! { <li class="bf-k">"Everything has a date."</li> })}
                                                }
                                            }}
                                        </ul>
                                    </section>
                                    {move || {
                                        // the soonest best day still ahead, as a card to act on
                                        let next = items.with_value(|v| v.iter()
                                            .filter(|a| a.publish_at.is_none() && a.status != "published")
                                            .filter_map(|a| a.suggest.clone().zip(a.peak.clone()).map(|(s, p)| (s, p, a.title.clone(), a.id.clone())))
                                            .min());
                                        next.map(|(s, p, t, id)| {
                                            let now = s <= o_today.get_value();
                                            let days = match (ymd(&s), ymd(&o_today.get_value())) {
                                                (Some(x), Some(y)) => day_number(x) - day_number(y),
                                                _ => 0,
                                            };
                                            let s2 = s.clone();
                                            view! {
                                                <section class="bf-card cl-box cl-next">
                                                    <h4>"Best time next" <span>{format!("peaks in {p}")}</span></h4>
                                                    <b class="cl-next__t">{t}</b>
                                                    <div class="cl-next__d">
                                                        <span><em>{if now { "Now".to_string() } else { short(&s) }}</em>
                                                            <small>{if now { "the peak is under seven weeks away".to_string() } else { format!("in {days} days · seven weeks before the peak") }}</small></span>
                                                    </div>
                                                    {can.then(|| view! {
                                                        <button type="button" class="bf-btn bf-btn--primary" on:click=move |_| schedule(id.clone(), s2.clone())>
                                                            {if now { "Schedule for today".to_string() } else { format!("Schedule for {}", short(&s)) }}
                                                        </button>
                                                    })}
                                                </section>
                                            }
                                        })
                                    }}
                                    <section class="bf-card cl-box">
                                        <h4>"This month"</h4>
                                        {move || {
                                            let Some((y, m)) = ym.get() else { return ().into_any() };
                                            let pre = format!("{y:04}-{m:02}-");
                                            let (sched, publ, days): (usize, usize, Vec<u32>) = items.with_value(|v| {
                                                let inm: Vec<&ArticleItem> = v.iter().filter(|a| a.publish_at.as_deref().is_some_and(|d| d.starts_with(&pre))).collect();
                                                (inm.iter().filter(|a| a.status != "published").count(),
                                                 inm.iter().filter(|a| a.status == "published").count(),
                                                 inm.iter().filter_map(|a| a.publish_at.as_deref().and_then(ymd).map(|x| x.2)).collect())
                                            });
                                            // weeks, Monday to Sunday, with nothing going out
                                            let lead = weekday(y, m, 1);
                                            let n = days_in(y, m);
                                            let weeks = (lead + n).div_ceil(7);
                                            let empty: Vec<String> = (0..weeks).filter_map(|w| {
                                                let from = (w * 7 + 1).saturating_sub(lead).max(1);
                                                let to = ((w + 1) * 7).saturating_sub(lead).min(n);
                                                (from <= to && !days.iter().any(|d| *d >= from && *d <= to)).then(|| format!("{} {from}–{to}", &MONTHS[(m - 1) as usize][..3]))
                                            }).collect();
                                            view! {
                                                <dl class="cl-kv">
                                                    <dt>"Scheduled"</dt><dd>{sched}</dd>
                                                    <dt>"Published"</dt><dd>{publ}</dd>
                                                    <dt>"Empty weeks"</dt><dd>{if empty.is_empty() { "none".to_string() } else { empty.join(", ") }}</dd>
                                                </dl>
                                            }.into_any()
                                        }}
                                    </section>
                                </aside>
                            </div>
                        }.into_any()
                    }
                })}
            </Transition>
        </div>
    }
}

/// Days since a fixed epoch, to count the days between two dates
fn day_number((y, m, d): (i32, u32, u32)) -> i64 {
    let (y, m) = if m <= 2 { (y as i64 - 1, m as i64 + 12) } else { (y as i64, m as i64) };
    365 * y + y / 4 - y / 100 + y / 400 + (153 * (m - 3) + 2) / 5 + d as i64
}

/// 2026-11-26 as "Nov 26"
fn short(d: &str) -> String {
    match ymd(d) {
        Some((_, m, day)) if (1..=12).contains(&m) => format!("{} {day}", &MONTHS[(m - 1) as usize][..3]),
        _ => d.to_string(),
    }
}
