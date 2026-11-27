//! Keyword gap: the comparisons as a list, the open one beside it. A gap is
//! read as pages, not phrases: the phrases a competitor wins land on a few
//! pages, and each page is one thing to write ("Kursy walut: 15 phrases,
//! 114K searches, best #3") instead of fifteen near-identical rows.

use super::*;
use crate::domain::{GapPhrase, GapRun, MARKETS};

/// One competitor page and the gap phrases it ranks for. `title` is its most
/// searched phrase; the address only names it when there is none
#[derive(Clone, Debug, PartialEq)]
pub(super) struct GapPageRow {
    pub url: String,
    pub path: String,
    pub title: String,
    pub phrases: Vec<GapPhrase>,
    pub volume: i64,
    pub best: i32,
}

/// The page's name from its address: the last path segment, words spaced,
/// first letter up ("/uslugi/doladowania-orange/" -> "Doladowania orange")
fn title_of(path: &str, domain: &str) -> String {
    let seg = path
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .unwrap_or("")
        .trim_end_matches(".html")
        .trim_end_matches(".htm")
        .replace(['-', '_'], " ");
    let seg = seg.trim();
    if seg.is_empty() {
        return format!("{domain} home page");
    }
    let mut c = seg.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => seg.to_string(),
    }
}

/// Groups a run's phrases by the competitor page that ranks, biggest first
pub(super) fn gap_pages(phrases: &[GapPhrase], domain: &str) -> Vec<GapPageRow> {
    let mut out: Vec<GapPageRow> = Vec::new();
    for p in phrases {
        let url = p.competitor_url.trim().to_string();
        match out.iter_mut().find(|r| r.url == url) {
            Some(r) => r.phrases.push(p.clone()),
            None => {
                let path = url
                    .trim_start_matches("https://")
                    .trim_start_matches("http://")
                    .split_once('/')
                    .map(|(_, rest)| format!("/{rest}"))
                    .unwrap_or_else(|| "/".into());
                out.push(GapPageRow { title: title_of(&path, domain), path, url, phrases: vec![p.clone()], volume: 0, best: i32::MAX });
            }
        }
    }
    for r in &mut out {
        r.phrases.sort_by_key(|p| std::cmp::Reverse(p.volume.unwrap_or(0)));
        // The most searched phrase names the page best: it is how people ask
        // for it, with the diacritics an address drops ("e-dowod" vs "e-dowód")
        if let Some(top) = r.phrases.first() {
            let mut c = top.keyword.trim().chars();
            if let Some(f) = c.next() {
                r.title = f.to_uppercase().collect::<String>() + c.as_str();
            }
        }
        r.volume = r.phrases.iter().filter_map(|p| p.volume).sum();
        r.best = r.phrases.iter().map(|p| p.competitor_rank).min().unwrap_or(0);
    }
    out.sort_by_key(|r| std::cmp::Reverse(r.volume));
    out
}

#[derive(Clone, Copy, PartialEq)]
enum View {
    Pages,
    Phrases,
}

#[component]
pub(super) fn GapPage() -> impl IntoView {
    let run = ServerAction::<RunKeywordGap>::new();
    let site = Resource::new(|| (), |_| my_domain());
    let history = Resource::new(move || run.version().get(), |_| list_gap_runs());
    let picked = RwSignal::new(None::<String>);
    let market = RwSignal::new("pl-pl".to_string());

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        if let Some(m) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item("atp.market").ok().flatten()) {
            market.set(m);
        }
    });
    // A new comparison opens itself
    Effect::new(move |_| {
        if run.version().get() > 0 {
            picked.set(None);
        }
    });

    view! {
        <div class="gp">
            <header class="gp-head">
                <h1>"Keyword gap"</h1>
                <span class="bf-k">"Pages a competitor ranks in the top 10 with, where your site does not rank at all"</span>
            </header>

            <Suspense fallback=|| ()>
                {move || site.get().and_then(|r| r.ok()).map(|mine| {
                    if mine.is_empty() {
                        view! { <p class="bf-card bf-empty gp-empty">"Set your site in the sidebar first; the gap is measured against it."</p> }.into_any()
                    } else {
                        view! {
                            <ActionForm action=run attr:class="bf-card gp-form">
                                <label class="rs-search__in gp-in">
                                    <input type="text" name="competitor" placeholder="Competitor, e.g. fitomed.pl" autocomplete="off" required/>
                                </label>
                                <span class="gp-vs">"vs "<b>{mine}</b></span>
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
                                <button type="submit" class="bf-btn bf-btn--primary gp-go" disabled=move || run.pending().get()>
                                    {move || if run.pending().get() { "Comparing..." } else { "Compare" }}
                                </button>
                            </ActionForm>
                        }.into_any()
                    }
                })}
            </Suspense>
            {move || run.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}

            <Transition fallback=|| ()>
                {move || history.get().and_then(|r| r.ok()).map(|runs| {
                    if runs.is_empty() {
                        return view! { <p class="bf-card bf-empty gp-empty">"No comparisons yet. Name a competitor above."</p> }.into_any();
                    }
                    let runs = StoredValue::new(runs);
                    let current = move || {
                        let id = picked.get();
                        runs.with_value(|rs| {
                            id.and_then(|id| rs.iter().find(|r| r.id == id).cloned())
                                .or_else(|| rs.iter().find(|r| r.total > 0).cloned())
                                .or_else(|| rs.first().cloned())
                        })
                    };
                    view! {
                        <div class="gp-md">
                            <nav class="bf-card gp-runs" aria-label="Comparisons">
                                <h3>"Comparisons"</h3>
                                {runs.with_value(|rs| rs.clone()).into_iter().map(|g| {
                                    let id = g.id.clone();
                                    let id2 = g.id.clone();
                                    let sum: i64 = g.phrases.iter().filter_map(|p| p.volume).sum();
                                    let zero = g.total == 0;
                                    view! {
                                        <button type="button" class="gp-run"
                                            aria-current=move || (current().map(|c| c.id) == Some(id.clone())).then_some("true")
                                            data-zero=zero.then_some("")
                                            on:click=move |_| picked.set(Some(id2.clone()))>
                                            <b>{g.competitor.clone()}</b>
                                            <span class="gp-run__v">{if zero { "no gap".to_string() } else { g.total.to_string() }}</span>
                                            <span title=format!("{} · {}", g.country.to_uppercase(), g.created_at)>{format!("vs {}", g.mine)}</span>
                                            <span class="gp-run__v">{(!zero).then(|| format!("{} / mo", format_volume(sum)))}</span>
                                        </button>
                                    }
                                }).collect_view()}
                            </nav>
                            {move || current().map(|g| view! { <GapDetail run=g/> })}
                        </div>
                    }.into_any()
                })}
            </Transition>
        </div>
    }
}

#[component]
fn GapDetail(run: GapRun) -> impl IntoView {
    let pages = StoredValue::new(gap_pages(&run.phrases, &run.competitor));
    let n_pages = pages.with_value(|p| p.len());
    let shown = run.phrases.len();
    let sum: i64 = run.phrases.iter().filter_map(|p| p.volume).sum();
    let market = format!("{}-{}", run.language, run.country);
    let view_mode = RwSignal::new(View::Pages);
    let query = RwSignal::new(String::new());
    let sort = RwSignal::new("volume");
    let open = RwSignal::new(None::<String>);
    let chosen = RwSignal::new(Vec::<String>::new());
    let limit = RwSignal::new(25usize);
    let brief = ServerAction::<CreateBriefs>::new();

    if run.total == 0 {
        return view! {
            <section class="bf-card gp-none">
                <h2>{format!("{} has no gap on {}", run.competitor, run.mine)}</h2>
                <p class="bf-p">{format!("No phrase where {} ranks in the top 10 and {} does not rank at all, in {}. Checked {}.", run.competitor, run.mine, run.country.to_uppercase(), run.created_at)}</p>
            </section>
        }.into_any();
    }

    let rows = move || {
        let q = query.get().trim().to_lowercase();
        let s = sort.get();
        let mut v: Vec<GapPageRow> = pages.with_value(|p| p.iter().filter(|r| {
            q.is_empty() || r.title.to_lowercase().contains(&q) || r.phrases.iter().any(|p| p.keyword.to_lowercase().contains(&q))
        }).cloned().collect());
        match s {
            "phrases" => v.sort_by_key(|r| std::cmp::Reverse(r.phrases.len())),
            "rank" => v.sort_by_key(|r| (r.best, std::cmp::Reverse(r.volume))),
            _ => {}
        }
        v
    };
    let picked_volume = move || {
        let c = chosen.get();
        pages.with_value(|p| p.iter().filter(|r| c.contains(&r.url)).map(|r| r.volume).sum::<i64>())
    };
    let topics = move || {
        let c = chosen.get();
        pages.with_value(|p| p.iter().filter(|r| c.contains(&r.url)).filter_map(|r| r.phrases.first().map(|x| x.keyword.clone())).collect::<Vec<_>>().join("\n"))
    };

    view! {
        <div class="gp-det">
            <section class="bf-card gp-strip">
                <div><b>{format!("{} phrases", run.total)}</b><span>{format!("{} ranks top 10, {} not at all", run.competitor, run.mine)}</span></div>
                <div><b>{format!("{} searches / mo", format_volume(sum))}</b><span>{format!("in the {shown} strongest, shown below")}</span></div>
                <div><b>{format!("{n_pages} pages")}</b><span>{format!("behind those phrases · {} · {}", run.country.to_uppercase(), run.created_at)}</span></div>
            </section>

            <section class="bf-card gp-table">
                <div class="gp-bar">
                    <div class="rs-seg" role="tablist" aria-label="Show">
                        <button type="button" role="tab" class="rs-seg__o" data-on=move || (view_mode.get() == View::Pages).then_some("")
                            aria-selected=move || (view_mode.get() == View::Pages).to_string() on:click=move |_| view_mode.set(View::Pages)>
                            "By page "<span class="rs-n">{n_pages}</span>
                        </button>
                        <button type="button" role="tab" class="rs-seg__o" data-on=move || (view_mode.get() == View::Phrases).then_some("")
                            aria-selected=move || (view_mode.get() == View::Phrases).to_string() on:click=move |_| view_mode.set(View::Phrases)>
                            "By phrase "<span class="rs-n">{shown}</span>
                        </button>
                    </div>
                    <input class="rs-filter" type="search" placeholder="Filter pages or phrases" aria-label="Filter"
                        prop:value=move || query.get() on:input=move |e| { limit.set(25); query.set(event_target_value(&e)) }/>
                    <select class="rs-market gp-sort" aria-label="Sort by" on:change=move |e| sort.set(match event_target_value(&e).as_str() {
                        "phrases" => "phrases",
                        "rank" => "rank",
                        _ => "volume",
                    })>
                        <option value="volume">"Most searched"</option>
                        <option value="phrases">"Most phrases"</option>
                        <option value="rank">"Best rank"</option>
                    </select>
                </div>

                {move || if view_mode.get() == View::Pages {
                    let all = rows();
                    let total_rows = all.len();
                    let max = all.iter().map(|r| r.volume).max().unwrap_or(1).max(1);
                    view! {
                        <div class="gp-row gp-row--h"><span></span><span>"Their page · the phrases it wins"</span><span>"Searches / mo"</span><span>"Phrases"</span><span>"Best rank"</span></div>
                        {all.into_iter().take(limit.get()).map(|r| {
                            // Stored, so the closures below are Copy and can be used twice
                            let key = StoredValue::new(r.url.clone());
                            let is_open = move || key.with_value(|k| open.get().as_deref() == Some(k.as_str()));
                            let is_on = move || key.with_value(|k| chosen.get().contains(k));
                            let pct = r.volume * 100 / max;
                            let more = r.phrases.len().saturating_sub(3);
                            let lead = r.phrases.iter().skip(1).take(2).map(|p| p.keyword.clone()).collect::<Vec<_>>().join(", ");
                            let lead = if lead.is_empty() { String::new() } else { format!(" · {lead}") };
                            let phrases = r.phrases.clone();
                            view! {
                                <div class="gp-row" data-sel=move || is_on().then_some("") data-open=move || is_open().then_some("")>
                                    <input type="checkbox" class="gp-pick" aria-label=format!("Pick {}", r.title)
                                        prop:checked=is_on
                                        on:change=move |_| { let url = key.get_value(); chosen.update(|c| if let Some(i) = c.iter().position(|u| u == &url) { c.remove(i); } else { c.push(url); }) }/>
                                    <button type="button" class="gp-t" aria-expanded=move || is_open().to_string()
                                        on:click=move |_| { let url = key.get_value(); open.update(|o| *o = if o.as_deref() == Some(url.as_str()) { None } else { Some(url) }) }>
                                        <b>{r.title.clone()}</b>
                                        <small>{format!("{}{lead}{}", r.path, if more > 0 { format!(" +{more}") } else { String::new() })}</small>
                                    </button>
                                    <span class="gp-vol"><span class="bf-bar"><i style=format!("width:{pct}%")></i></span><span>{format_volume(r.volume)}</span></span>
                                    <span class="gp-n">{r.phrases.len()}</span>
                                    <span class="gp-rk" data-top=(r.best <= 4).then_some("")>{format!("#{}", r.best)}</span>
                                    {move || is_open().then(|| view! {
                                        <div class="gp-sub">
                                            {phrases.iter().map(|p| view! {
                                                <span>{p.keyword.clone()}<em>{format!("{} · #{}", p.volume.map(format_volume).unwrap_or_else(|| "–".into()), p.competitor_rank)}</em></span>
                                            }).collect_view()}
                                            <a class="bf-link" href=r.url.clone() target="_blank" rel="noreferrer">"Open their page ↗"</a>
                                        </div>
                                    })}
                                </div>
                            }
                        }).collect_view()}
                        {(total_rows > limit.get()).then(|| view! {
                            <button type="button" class="gp-more" on:click=move |_| limit.update(|l| *l += 50)>{format!("Show more ({} left)", total_rows - limit.get())}</button>
                        })}
                        {(total_rows == 0).then(|| view! { <p class="bf-empty">"Nothing matches."</p> })}
                    }.into_any()
                } else {
                    let q = query.get().trim().to_lowercase();
                    let mut list: Vec<(GapPhrase, String)> = pages.with_value(|p| p.iter().flat_map(|r| r.phrases.iter().map(|x| (x.clone(), r.title.clone()))).collect());
                    list.retain(|(p, _)| q.is_empty() || p.keyword.to_lowercase().contains(&q));
                    match sort.get() {
                        "rank" => list.sort_by_key(|(p, _)| p.competitor_rank),
                        _ => list.sort_by_key(|(p, _)| std::cmp::Reverse(p.volume.unwrap_or(0))),
                    }
                    let total_rows = list.len();
                    view! {
                        <div class="gp-ph gp-ph--h"><span>"Phrase"</span><span>"Their page"</span><span>"Searches"</span><span>"CPC"</span><span>"Rank"</span></div>
                        {list.into_iter().take(limit.get()).map(|(p, title)| view! {
                            <div class="gp-ph">
                                <a href=format!("https://www.google.com/search?q={}", urlencode(&p.keyword)) target="_blank" rel="noreferrer">{p.keyword.clone()}</a>
                                <a class="gp-ph__p" href=p.competitor_url.clone() target="_blank" rel="noreferrer">{title}</a>
                                <span class="gp-n">{p.volume.map(format_volume).unwrap_or_default()}</span>
                                <span class="gp-n">{p.cpc.filter(|c| *c > 0.0).map(|c| format!("${c:.2}")).unwrap_or_default()}</span>
                                <span class="gp-rk" data-top=(p.competitor_rank <= 4).then_some("")>{format!("#{}", p.competitor_rank)}</span>
                            </div>
                        }).collect_view()}
                        {(total_rows > limit.get()).then(|| view! {
                            <button type="button" class="gp-more" on:click=move |_| limit.update(|l| *l += 50)>{format!("Show more ({} left)", total_rows - limit.get())}</button>
                        })}
                    }.into_any()
                }}

                <div class="gp-sel">
                    <span>{move || {
                        let n = chosen.get().len();
                        if n == 0 { "Tick pages to brief them: one brief per page, on its most searched phrase".to_string() }
                        else { format!("{n} {} · {} searches / mo", if n == 1 { "page" } else { "pages" }, format_volume(picked_volume())) }
                    }}</span>
                    <ActionForm action=brief attr:class="gp-brief">
                        <input type="hidden" name="market" value=market/>
                        <input type="hidden" name="search_id" value=""/>
                        <textarea name="topics" class="hidden-item" prop:value=topics></textarea>
                        <button type="submit" class="bf-btn bf-btn--primary"
                            disabled=move || { let n = chosen.get().len(); n == 0 || n > 20 || brief.pending().get() }>
                            {move || match (brief.pending().get(), chosen.get().len()) {
                                (true, _) => "Creating...".to_string(),
                                (_, 0) => "Brief pages".to_string(),
                                (_, n) if n > 20 => "At most 20 at a time".to_string(),
                                (_, 1) => "Brief 1 page".to_string(),
                                (_, n) => format!("Brief {n} pages"),
                            }}
                        </button>
                    </ActionForm>
                </div>
                {move || brief.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}
            </section>
        </div>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(k: &str, v: i64, rank: i32, url: &str) -> GapPhrase {
        GapPhrase { keyword: k.into(), volume: Some(v), cpc: None, competitor_rank: rank, competitor_url: url.into() }
    }

    #[test]
    fn phrases_on_one_page_become_one_row() {
        let u = "https://www.mbank.pl/indywidualny/uslugi/telefonia/doladowania-orange/";
        let rows = gap_pages(&[
            p("orange doładowania", 27100, 4, u),
            p("kursy walut na żywo", 60500, 9, "https://www.mbank.pl/serwis-ekonomiczny/kursy-walut/"),
            p("doładowania orange", 49500, 4, u),
            p("orange doładowanie", 27100, 5, u),
        ], "mbank.pl");
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Doładowania orange");
        assert_eq!(rows[0].path, "/indywidualny/uslugi/telefonia/doladowania-orange/");
        assert_eq!(rows[0].volume, 103_700);
        assert_eq!(rows[0].best, 4);
        assert_eq!(rows[0].phrases[0].keyword, "doładowania orange");
        assert_eq!(rows[1].title, "Kursy walut na żywo");
    }

    #[test]
    fn a_bare_domain_is_the_home_page() {
        assert_eq!(title_of("/", "hbo.pl"), "hbo.pl home page");
        assert_eq!(title_of("/serial.html?x=1", "hbo.pl"), "Serial");
    }
}
