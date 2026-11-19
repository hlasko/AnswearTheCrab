//! The research start page: the search, the watched topics as cards, then one
//! table of everything researched. Each topic appears once, with the sources
//! it was run on and how many briefs came from it, because a list of runs
//! (one row per keyword, source and locale) repeated the same topic three
//! times and said nothing about what had been done with it.

use super::*;
use crate::domain::{SearchDiff, Source, WatchSummary, MARKETS};
use serde::{Deserialize, Serialize};

/// One run of a topic on one source
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TopicSource {
    pub source: String,
    pub search_id: String,
    pub count: i32,
    pub status: String,
}

/// A researched topic: one keyword in one market, across its sources
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TopicRow {
    pub keyword: String,
    pub language: String,
    pub country: String,
    pub sources: Vec<TopicSource>,
    pub briefs: i64,
    pub latest_brief: Option<String>,
    pub watched: bool,
    pub age: String,
}

#[server(ResearchTopics, "/api")]
pub async fn research_topics() -> Result<Vec<TopicRow>, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    type Row = (
        uuid::Uuid,
        String,
        String,
        String,
        String,
        i32,
        chrono::DateTime<chrono::Utc>,
        String,
        i64,
        Option<uuid::Uuid>,
        bool,
    );
    // The newest run per keyword, source and market, with the briefs made
    // from any run of that keyword in that market and whether it is watched.
    let rows: Vec<Row> = sqlx::query_as(
        "with latest as (
            select distinct on (lower(keyword), source, language, country)
                   id, keyword, language, country, status, suggestion_count, created_at, source
              from searches where project_id = $1
             order by lower(keyword), source, language, country, created_at desc
         ), runs as (
            select s.id, lower(s.keyword) k, s.language, s.country
              from searches s where s.project_id = $1
         )
         select l.id, l.keyword, l.language, l.country, l.status, l.suggestion_count,
                l.created_at, l.source,
                (select count(*) from briefs b join runs r on r.id = b.search_id
                  where b.project_id = $1 and r.k = lower(l.keyword)
                    and r.language = l.language and r.country = l.country),
                (select b.id from briefs b join runs r on r.id = b.search_id
                  where b.project_id = $1 and r.k = lower(l.keyword)
                    and r.language = l.language and r.country = l.country
                  order by b.created_at desc limit 1),
                exists(select 1 from watches w where w.project_id = $1 and w.enabled
                         and lower(w.keyword) = lower(l.keyword)
                         and w.language = l.language and w.country = l.country)
           from latest l
          order by l.created_at desc
          limit 400",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;

    // Rows come newest first, so the first row of a topic sets its name and age
    let mut out: Vec<TopicRow> = Vec::new();
    for r in rows {
        let key = (r.1.to_lowercase(), r.2.clone(), r.3.clone());
        let src = TopicSource { source: r.7.clone(), search_id: r.0.to_string(), count: r.5, status: r.4.clone() };
        match out.iter_mut().find(|t| (t.keyword.to_lowercase(), t.language.clone(), t.country.clone()) == key) {
            Some(t) => t.sources.push(src),
            None => out.push(TopicRow {
                keyword: r.1,
                language: r.2,
                country: r.3,
                sources: vec![src],
                briefs: r.8,
                latest_brief: r.9.map(|u| u.to_string()),
                watched: r.10,
                age: ssr::humanise_age(r.6),
            }),
        }
    }
    Ok(out)
}

fn source_class(s: &str) -> &'static str {
    match s {
        "youtube" => "rs-src--y",
        "bing" => "rs-src--b",
        "perplexity" => "rs-src--p",
        _ => "rs-src--g",
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    Watched,
    Briefed,
}

#[component]
pub(super) fn ResearchPage() -> impl IntoView {
    let submit = ServerAction::<CreateSearch>::new();
    let refreshed = RwSignal::new(0u32);
    let topics = Resource::new(move || (submit.version().get(), refreshed.get()), |_| research_topics());
    let watches = Resource::new(move || refreshed.get(), |_| list_watches());
    let filter = RwSignal::new(Filter::All);
    let query = RwSignal::new(String::new());
    let quick = RwSignal::new(false);
    let source = RwSignal::new("google".to_string());
    let market = RwSignal::new(String::new());
    let changes = RwSignal::new(None::<WatchSummary>);

    // While anything is running, poll so the table fills in on its own
    #[cfg(feature = "hydrate")]
    {
        use leptos::leptos_dom::helpers::set_interval_with_handle;
        use std::time::Duration;
        if let Ok(handle) = set_interval_with_handle(
            move || {
                let busy = matches!(topics.get_untracked(), Some(Ok(ref l))
                    if l.iter().any(|t| t.sources.iter().any(|s| s.status == "pending" || s.status == "running")));
                if busy {
                    refreshed.update(|t| *t += 1);
                }
            },
            Duration::from_millis(2500),
        ) {
            on_cleanup(move || handle.clear());
        }
        // The depth and market the reader used last
        Effect::new(move |_| {
            let st = web_sys::window().and_then(|w| w.local_storage().ok().flatten());
            if let Some(st) = st {
                if st.get_item("atp.light").ok().flatten().as_deref() == Some("1") {
                    quick.set(true);
                }
                if let Some(m) = st.get_item("atp.market").ok().flatten() {
                    market.set(m);
                }
            }
        });
        // No remembered market: take the one of the newest topic
        Effect::new(move |_| {
            if market.get_untracked().is_empty() {
                if let Some(Ok(l)) = topics.get() {
                    if let Some(t) = l.first() {
                        market.set(format!("{}-{}", t.language, t.country));
                    }
                }
            }
        });
    }
    let remember = move |k: &'static str, v: String| {
        #[cfg(feature = "hydrate")]
        if let Some(st) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = st.set_item(k, &v);
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = (k, v);
    };

    view! {
        <div class="rs">
            <header class="rs-head">
                <h1>"Research"</h1>
            </header>

            <ActionForm action=submit attr:class="bf-card rs-search">
                <label class="rs-search__in">
                    <svg width="18" height="18" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" aria-hidden="true"><circle cx="7" cy="7" r="4.5"/><path d="M10.5 10.5l3 3"/></svg>
                    <input type="text" name="keyword" placeholder="Topic to research, e.g. ekspres do kawy" required autofocus autocomplete="off"/>
                </label>
                <div class="rs-search__row">
                    <div class="rs-seg" role="radiogroup" aria-label="Source">
                        {Source::all().iter().map(|s| {
                            let v = s.as_str();
                            view! {
                                <label class="rs-seg__o" data-on=move || (source.get() == v && !(quick.get() && v != "google")).then_some("")
                                    data-off=move || (quick.get() && v != "google").then_some("")>
                                    <input type="radio" name="source" value=v
                                        prop:checked=move || source.get() == v
                                        disabled=move || quick.get() && v != "google"
                                        on:change=move |_| source.set(v.to_string())/>
                                    <i class=source_class(v)></i>{s.label()}
                                </label>
                            }
                        }).collect_view()}
                    </div>
                    <select name="market" class="rs-market" aria-label="Market"
                        prop:value=move || market.get()
                        on:change=move |e| { let v = event_target_value(&e); remember("atp.market", v.clone()); market.set(v) }>
                        {MARKETS.iter().map(|m| view! {
                            <option value=format!("{}-{}", m.language, m.country)>{m.label}</option>
                        }).collect_view()}
                    </select>
                    <div class="rs-seg" role="radiogroup" aria-label="Depth">
                        <label class="rs-seg__o" data-on=move || quick.get().then_some("")>
                            <input type="radio" name="light" value="on" prop:checked=move || quick.get()
                                on:change=move |_| { quick.set(true); remember("atp.light", "1".into()) }/>"Quick"
                        </label>
                        <label class="rs-seg__o" data-on=move || (!quick.get()).then_some("")>
                            <input type="radio" name="light" value="off" prop:checked=move || !quick.get()
                                on:change=move |_| { quick.set(false); remember("atp.light", "0".into()) }/>"Full"
                        </label>
                    </div>
                    <span class="rs-hint">
                        {move || if quick.get() {
                            "Quick: ~14 queries, People Also Ask and 150 phrases, Google only; A–Z later"
                        } else if source.get() == "perplexity" {
                            "Perplexity is read from its search box, about a minute; no volume"
                        } else {
                            "Full: every modifier and the alphabet"
                        }}
                    </span>
                    <button type="submit" class="bf-btn bf-btn--primary rs-go" disabled=move || submit.pending().get()>
                        {move || if submit.pending().get() { "Starting..." } else { "Research" }}
                    </button>
                </div>
                {move || submit.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}
            </ActionForm>

            <Suspense fallback=|| ()>
                {move || watches.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|l| view! {
                    <div class="rs-watch">
                        {l.into_iter().map(|w| {
                            let moved = w.added + w.removed > 0;
                            let href = w.latest_search.clone().map(|s| format!("/search/{s}"));
                            let meta = format!(
                                "{} · {} · {}",
                                w.country.to_uppercase(),
                                Source::parse(&w.source).label(),
                                if w.enabled { format!("checked {} · every {} days", w.age, w.every_days) } else { format!("last {}", w.age) }
                            );
                            let w2 = w.clone();
                            view! {
                                <section class="bf-card rs-wc" data-off=(!w.enabled).then_some("")>
                                    <div class="rs-wc__t">
                                        <span>{w.keyword.clone()}</span>
                                        {if !w.enabled {
                                            view! { <span class="bf-pill rs-pill--grey">"Paused"</span> }.into_any()
                                        } else if moved {
                                            view! { <span class="rs-delta">
                                                <span class="rs-d rs-d--up">{format!("+{} new", w.added)}</span>
                                                <span class="rs-d rs-d--down">{format!("−{} gone", w.removed)}</span>
                                            </span> }.into_any()
                                        } else {
                                            view! { <span class="bf-pill rs-pill--grey">"No change"</span> }.into_any()
                                        }}
                                    </div>
                                    <span class="bf-k">{meta}</span>
                                    {if moved && w.enabled {
                                        view! { <button type="button" class="bf-link" on:click=move |_| changes.set(Some(w2.clone()))>"See what changed ›"</button> }.into_any()
                                    } else {
                                        match href {
                                            Some(h) => view! { <A href=h attr:class="bf-link">"Open ›"</A> }.into_any(),
                                            None => ().into_any(),
                                        }
                                    }}
                                </section>
                            }
                        }).collect_view()}
                    </div>
                })}
            </Suspense>

            <section class="bf-card rs-table">
                <Suspense fallback=move || view! { <p class="bf-empty">"Loading..."</p> }>
                    {move || topics.get().map(|res| match res {
                        Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                        Ok(list) if list.is_empty() => view! { <p class="bf-empty">"Nothing yet. Research your first topic above."</p> }.into_any(),
                        Ok(list) => {
                            let n_all = list.len();
                            let n_w = list.iter().filter(|t| t.watched).count();
                            let n_b = list.iter().filter(|t| t.briefs > 0).count();
                            let list = StoredValue::new(list);
                            let shown = move || {
                                let q = query.get().trim().to_lowercase();
                                let f = filter.get();
                                list.with_value(|l| l.iter().filter(|t| match f {
                                    Filter::All => true,
                                    Filter::Watched => t.watched,
                                    Filter::Briefed => t.briefs > 0,
                                } && (q.is_empty() || t.keyword.to_lowercase().contains(&q))).cloned().collect::<Vec<_>>())
                            };
                            view! {
                                <div class="rs-bar">
                                    <div class="rs-seg" role="tablist" aria-label="Show">
                                        {[(Filter::All, "All", n_all), (Filter::Watched, "Watched", n_w), (Filter::Briefed, "With a brief", n_b)].into_iter().map(|(f, l, n)| view! {
                                            <button type="button" role="tab" class="rs-seg__o" aria-selected=move || (filter.get() == f).to_string()
                                                data-on=move || (filter.get() == f).then_some("") on:click=move |_| filter.set(f)>
                                                {l}" "<span class="rs-n">{n}</span>
                                            </button>
                                        }).collect_view()}
                                    </div>
                                    <input class="rs-filter" type="search" placeholder="Filter topics" aria-label="Filter topics"
                                        prop:value=move || query.get() on:input=move |e| query.set(event_target_value(&e))/>
                                </div>
                                <div class="rs-tr rs-tr--h"><span>"Topic"</span><span>"Market"</span><span>"Sources"</span><span>"Phrases"</span><span>"Brief"</span><span>"Last run"</span><span></span></div>
                                {move || {
                                    let rows = shown();
                                    if rows.is_empty() {
                                        return view! { <p class="bf-empty">"No topics match."</p> }.into_any();
                                    }
                                    rows.into_iter().map(|t| {
                                        let first = t.sources.first().cloned();
                                        let href = first.as_ref().map(|s| format!("/search/{}", s.search_id)).unwrap_or_default();
                                        let phrases = t.sources.iter().map(|s| s.count.to_string()).collect::<Vec<_>>().join(" · ");
                                        let busy = t.sources.iter().find(|s| s.status == "pending" || s.status == "running").map(|s| s.status.clone());
                                        let failed = t.sources.iter().all(|s| s.status == "failed");
                                        let update_id = t.sources.iter().find(|s| s.status == "done").map(|s| s.search_id.clone());
                                        let srcs = t.sources.clone().into_iter().map(|s| view! {
                                            <A href=format!("/search/{}", s.search_id) attr:class="rs-src">
                                                <i class=source_class(&s.source)></i>{Source::parse(&s.source).label()}
                                            </A>
                                        }).collect_view();
                                        view! {
                                            <div class="rs-tr">
                                                <A href=href.clone() attr:class="rs-t">
                                                    {t.watched.then(|| view! { <svg class="rs-eye" viewBox="0 0 16 16" aria-label="Watched"><path d="M1.5 8s2.4-4.5 6.5-4.5S14.5 8 14.5 8 12.1 12.5 8 12.5 1.5 8 1.5 8z" fill="none" stroke="currentColor" stroke-width="1.4"/><circle cx="8" cy="8" r="1.8" fill="currentColor"/></svg> })}
                                                    <span>{t.keyword.clone()}</span>
                                                </A>
                                                <span class="rs-m">{t.country.to_uppercase()}</span>
                                                <span class="rs-srcs">{srcs}</span>
                                                <span class="rs-q">
                                                    {match (busy, failed) {
                                                        (Some(b), _) => view! { <span class=format!("badge badge-{b}")>{b.clone()}</span> }.into_any(),
                                                        (None, true) => view! { <span class="badge badge-failed">"failed"</span> }.into_any(),
                                                        _ => phrases.into_any(),
                                                    }}
                                                </span>
                                                <span class="rs-b">
                                                    {match (t.briefs, t.latest_brief.clone()) {
                                                        (0, _) | (_, None) => view! { <span class="bf-dim">"—"</span> }.into_any(),
                                                        (n, Some(id)) => view! { <A href=format!("/brief/{id}")>{if n == 1 { "1 brief".to_string() } else { format!("{n} briefs") }}</A> }.into_any(),
                                                    }}
                                                </span>
                                                <span class="rs-age">{t.age.clone()}</span>
                                                <span class="rs-act">{update_id.map(|id| view! { <UpdateButton id refreshed/> })}</span>
                                            </div>
                                        }
                                    }).collect_view().into_any()
                                }}
                            }.into_any()
                        }
                    })}
                </Suspense>
            </section>

            {move || changes.get().map(|w| view! { <ChangesDrawer watch=w close=changes/> })}
        </div>
    }
}

/// What a watched topic gained and lost since the run before
#[component]
fn ChangesDrawer(watch: WatchSummary, close: RwSignal<Option<WatchSummary>>) -> impl IntoView {
    let id = watch.latest_search.clone().unwrap_or_default();
    let diff = Resource::new(move || id.clone(), compare_search);
    let href = watch.latest_search.clone().map(|s| format!("/search/{s}")).unwrap_or_default();

    #[cfg(feature = "hydrate")]
    {
        use wasm_bindgen::{closure::Closure, JsCast};
        if let Some(win) = web_sys::window() {
            let cb = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
                if e.key() == "Escape" {
                    close.set(None);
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
        }
    }

    let list = |items: Vec<String>, k: &'static str| {
        items.into_iter().map(|t| view! {
            <div class="rs-ch" data-k=k><span class="rs-ch__s">{if k == "+" { "+" } else { "−" }}</span><span>{t}</span></div>
        }).collect_view()
    };
    view! {
        <div class="bf-scrim" on:click=move |_| close.set(None)></div>
        <aside class="bf-drawer" role="dialog" aria-modal="true" aria-label="What changed">
            <div class="bf-drawer__h">
                <div class="bf-drawer__top"><span class="bf-k">{format!("Watched · {} · {}", watch.country.to_uppercase(), Source::parse(&watch.source).label())}</span>
                    <button type="button" class="bf-x" aria-label="Close" on:click=move |_| close.set(None)>"×"</button></div>
                <h2>{watch.keyword.clone()}</h2>
                <span class="rs-delta">
                    <span class="rs-d rs-d--up">{format!("+{} new", watch.added)}</span>
                    <span class="rs-d rs-d--down">{format!("−{} gone", watch.removed)}</span>
                </span>
            </div>
            <div class="bf-drawer__b">
                <Suspense fallback=|| view! { <p class="bf-empty">"Loading..."</p> }>
                    {move || diff.get().map(|r| match r {
                        Ok(Some(SearchDiff { added, removed, previous, .. })) => view! {
                            <p class="bf-k rs-since">{format!("Compared with the run of {}", previous.age)}</p>
                            {(!added.is_empty()).then(|| view! { <h3 class="rs-ch__h">"New"</h3> })}
                            {list(added.into_iter().map(|s| s.text).collect(), "+")}
                            {(!removed.is_empty()).then(|| view! { <h3 class="rs-ch__h">"Gone"</h3> })}
                            {list(removed.into_iter().map(|s| s.text).collect(), "-")}
                        }.into_any(),
                        Ok(None) => view! { <p class="bf-empty">"Only one run so far; nothing to compare yet."</p> }.into_any(),
                        Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                    })}
                </Suspense>
            </div>
            <div class="bf-drawer__f"><A href=href attr:class="bf-btn">"Open the results"</A></div>
        </aside>
    }
}
