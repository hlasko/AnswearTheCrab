//! A search result, in reading order: what the numbers say (four verdicts),
//! one AI reading, then the phrases as one table to tick for a brief, then
//! the rest. The wheels only appear once there are enough phrases to make a
//! wheel worth reading; below that the groups are a short list. The three AI
//! readings the page used to print in full sit in one drawer.

use super::*;
use crate::domain::{Category, SearchResult, Source, Suggestion};

/// Wheels need enough phrases to say something; below this a list reads better
const WHEEL_FROM: usize = 12;

pub(super) struct Verdict {
    pub k: &'static str,
    pub title: String,
    pub sub: String,
}

fn median(mut v: Vec<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    v.get(v.len() / 2).copied()
}

/// Four verdicts from the phrases alone: demand, the main phrase's trend,
/// paid competition, and whether anyone asks it as a question.
pub(super) fn verdicts(items: &[Suggestion]) -> [Verdict; 4] {
    let with_vol: Vec<&Suggestion> = items.iter().filter(|s| s.search_volume.unwrap_or(0) > 0).collect();
    let sum: i64 = with_vol.iter().filter_map(|s| s.search_volume).sum();
    let top = with_vol.iter().max_by_key(|s| s.search_volume.unwrap_or(0)).copied();

    let demand = match top {
        Some(t) => Verdict {
            k: if sum >= 1000 { "ok" } else { "mid" },
            title: format!("~{} searches / mo", format_volume(sum)),
            sub: format!("across {} phrases, top one {}", with_vol.len(), format_volume(t.search_volume.unwrap_or(0))),
        },
        None => Verdict { k: "none", title: "No volume data".into(), sub: format!("{} phrases, none measured", items.len()) },
    };

    let trend = match top.and_then(|t| t.trend_yearly) {
        Some(t) if t <= -20 => Verdict { k: "bad", title: format!("Falling {t}%"), sub: "main phrase, year on year".into() },
        Some(t) if t >= 20 => Verdict { k: "ok", title: format!("Rising +{t}%"), sub: "main phrase, year on year".into() },
        Some(t) => Verdict { k: "mid", title: "Steady".into(), sub: format!("main phrase {}{t}% a year", if t > 0 { "+" } else { "" }) },
        None => Verdict { k: "none", title: "No trend data".into(), sub: "Run again to fetch it".into() },
    };

    let comps: Vec<i32> = items.iter().filter_map(|s| s.competition).collect();
    let cpc = median(items.iter().filter_map(|s| s.cpc).filter(|c| *c > 0.0).collect());
    let cpc_s = cpc.map(|c| format!(", CPC ${c:.2}")).unwrap_or_default();
    let competition = match (comps.iter().min(), comps.iter().max()) {
        (Some(lo), Some(hi)) => {
            let mid = median(comps.iter().map(|c| f64::from(*c)).collect()).unwrap_or(0.0);
            let (k, title) = if mid < 30.0 {
                ("ok", "Low competition")
            } else if mid < 60.0 {
                ("mid", "Some competition")
            } else {
                ("bad", "Contested by advertisers")
            };
            let range = if lo == hi { format!("{lo}") } else { format!("{lo}–{hi}") };
            Verdict { k, title: title.into(), sub: format!("paid {range} of 100{cpc_s}") }
        }
        _ => Verdict { k: "none", title: "No competition data".into(), sub: "from paid providers only".into() },
    };

    let questions = items.iter().filter(|s| s.category == Category::Questions.as_str()).count();
    let asked = items.iter().filter(|s| s.is_asked()).count();
    let ask = if questions > 0 {
        Verdict { k: "ok", title: format!("{questions} questions"), sub: if asked > 0 { format!("{asked} phrases asked of assistants") } else { "asked as questions on Google".into() } }
    } else if asked > 0 {
        Verdict { k: "ok", title: format!("{asked} asked of assistants"), sub: "no question phrases on Google".into() }
    } else {
        Verdict { k: "none", title: "Nobody asks it".into(), sub: "0 questions: a list, not an FAQ".into() }
    };
    [demand, trend, competition, ask]
}

#[component]
pub(super) fn ResultView(result: SearchResult) -> impl IntoView {
    let s = result.search.clone();
    let running = s.status == "pending" || s.status == "running";
    let csv_href = format!("/export/{}.csv", s.id);
    let market = format!("{}-{}", s.language, s.country);
    let total = result.suggestions.len();
    let reading = RwSignal::new(false);
    // The answer engine loads only once its section is opened: it is paid,
    // slow, and empty for many topics
    let engine = RwSignal::new(false);

    // The global filter only earns its place on big results; a small one has
    // the table's own filter.
    let filter = RwSignal::new(String::new());
    let all = StoredValue::new(result.suggestions.clone());
    let filtered = Memo::new(move |_| {
        let q = filter.get().trim().to_lowercase();
        all.with_value(|items| {
            if q.is_empty() {
                items.clone()
            } else {
                items.iter().filter(|s| s.text.to_lowercase().contains(&q)).cloned().collect::<Vec<_>>()
            }
        })
    });
    let verdict_list = verdicts(&result.suggestions);
    let in_groups: usize = group(&result.suggestions).iter().map(|(_, gs)| gs.iter().map(|(_, v)| v.len()).sum::<usize>()).sum();
    let wheels = in_groups >= WHEEL_FROM;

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

    let id = s.id.clone();
    name_page(s.keyword.clone());
    view! {
        <div class="rv">
            <header class="bf-head">
                <div class="bf-head__l">
                    <span class="bf-k">
                        {format!("{} · {} · {} phrases · {}", s.country.to_uppercase(), Source::parse(&s.source).label(), total, s.age)}
                        {(s.status != "done").then(|| view! { " · " <span class=format!("badge badge-{}", s.status)>{s.status.clone()}</span> })}
                    </span>
                    <h1>{s.keyword.clone()}</h1>
                </div>
                <div class="rv-acts">
                    <details class="bf-export">
                        <summary>"Export"</summary>
                        <div class="bf-export__menu"><a href=csv_href download>"Phrases (.csv)"</a></div>
                    </details>
                    <RerunButton id=s.id.clone()/>
                    <WatchToggle id=s.id.clone()/>
                </div>
            </header>
            {s.error.clone().map(|e| view! { <p class="error">{e}</p> })}
            {running.then(|| view! {
                <p class="working">
                    {if s.source == "perplexity" {
                        "Typing into Perplexity's search box, about a minute. This page refreshes itself..."
                    } else {
                        "Working on it, this page refreshes automatically..."
                    }}
                </p>
            })}

            {(total > 0).then(|| view! {
                <section class="bf-card rv-verdicts">
                    {verdict_list.into_iter().map(|v| view! {
                        <div class="bf-verdict"><i class="bf-dot" data-k=v.k></i><b>{v.title}</b><span>{v.sub}</span></div>
                    }).collect_view()}
                </section>
            })}

            <LightPanel id=s.id.clone() running/>
            <ChangesSince id=s.id.clone()/>

            {(total > 0).then(|| view! {
                <section class="bf-card rv-read">
                    <div class="rv-read__h">
                        <span class="bf-k">"AI reading"</span>
                        <button type="button" class="bf-btn" on:click=move |_| reading.set(true)>"Full reading ›"</button>
                    </div>
                    <div class="rv-read__b"><Summarise kind="priorities" search_id=s.id.clone()/></div>
                </section>
            })}

            {(s.source != "bing").then(|| view! {
                <BingStrip items=result.suggestions.clone() country=s.country.clone()/>
            })}

            {(total > 50).then(|| view! {
                <div class="filter-bar">
                    <input type="search" placeholder="Filter everything below" aria-label="Filter suggestions"
                        on:input=move |ev| filter.set(event_target_value(&ev)) prop:value=move || filter.get()/>
                    <span class="filter-count">
                        {move || {
                            let n = filtered.get().len();
                            if n == total { format!("{total} suggestions") } else { format!("{n} of {total} suggestions") }
                        }}
                    </span>
                </div>
            })}

            // On big results the ranked topics come first: that is where a
            // reader chooses what to write.
            {
                let seed = s.keyword.clone();
                let market = market.clone();
                let id = s.id.clone();
                move || {
                    let list = filtered.get();
                    (list.len() > 10).then(|| view! {
                        <Priorities seed=seed.clone() items=list market=market.clone() search_id=id.clone()/>
                    })
                }
            }

            // The phrases, as one table to tick from
            {
                let language = s.language.clone();
                let country = s.country.clone();
                let source = s.source.clone();
                let id_for_intent = s.id.clone();
                move || {
                    let list = filtered.get();
                    (!list.is_empty()).then(|| view! {
                        <IntentBreakdown items=list language=language.clone() country=country.clone()
                                         source=source.clone() search_id=id_for_intent.clone()/>
                    })
                }
            }
            {(total > 0).then(|| view! {
                <div class="rv-pick"><BriefBar id=s.id.clone() market=market.clone()/>
                    <span class="bf-k">"Tick phrases in the table" {wheels.then_some(" or the wheels")} " to brief them."</span></div>
            })}

            {
            let keyword = s.keyword.clone();
            move || {
                let groups = group(&filtered.get());
                if groups.is_empty() {
                    let msg = if running {
                        "Working on it..."
                    } else if total > 0 {
                        return ().into_any();
                    } else {
                        "The search engine has no suggestions for this keyword. Try a broader one."
                    };
                    return view! { <p class="empty">{msg}</p> }.into_any();
                }
                if !wheels {
                    return view! { <GroupList groups/> }.into_any();
                }
                let active_tab = RwSignal::new(0usize);
                let tabs: Vec<(String, usize)> = groups
                    .iter()
                    .map(|(cat, gs)| (cat.label().to_string(), gs.iter().map(|(_, v)| v.len()).sum()))
                    .collect();
                let navigation = SidebarResults { keyword: keyword.clone(), tabs, active: active_tab };
                let sidebar = expect_context::<RwSignal<Option<SidebarResults>>>();
                let registered = RwSignal::new(false);
                let sidebar_navigation = navigation.clone();
                Effect::new(move |_| {
                    sidebar.set(Some(sidebar_navigation.clone()));
                    registered.set(true);
                });
                on_cleanup(move || { sidebar.try_set(None); });
                view! {
                    {move || (!registered.get()).then(|| view! {
                        <div class="result-inline-nav"><ResultNavigation navigation=navigation.clone()/></div>
                    })}
                    <div class="wheels">
                        {groups.into_iter().enumerate().map(|(index, (cat, gs))| view! {
                            <CategoryBlock cat gs active_tab index/>
                        }).collect_view()}
                    </div>
                }.into_any()
            }
            }

            {
                let seed = s.keyword.clone();
                move || {
                    let list = filtered.get();
                    (list.len() > 10).then(|| view! { <Clusters seed=seed.clone() items=list/> })
                }
            }
            <SourceOverlapView id=s.id.clone()/>
            {
                let seed = s.keyword.clone();
                let clusters = crate::aeo::cluster(&seed, &result.suggestions);
                let mut phrases = vec![seed.clone()];
                phrases.extend(
                    clusters.iter()
                        .filter(|c| c.len() > 1 && !c.label.eq_ignore_ascii_case(&seed))
                        .take(9)
                        .map(|c| c.label.clone()),
                );
                view! { <YoutubeSection id=s.id.clone() keyword=seed phrases=phrases/> }
            }
            // Paid and slow, and empty for many topics: closed until wanted
            // The first toggle can only be an opening: load it then and keep it
            <details class="bf-card rv-more" on:toggle=move |_| engine.set(true)>
                <summary>
                    <span class="rv-more__t">"Ask the answer engine"</span>
                    <span class="bf-k">"Perplexity: which sites it cites for this topic's questions"</span>
                </summary>
                {
                    let id = s.id.clone();
                    move || engine.get().then(|| view! { <AnswerEngine id=id.clone()/> })
                }
            </details>

            {move || reading.get().then(|| {
                let id = id.clone();
                view! {
                    <div class="bf-scrim" on:click=move |_| reading.set(false)></div>
                    <aside class="bf-drawer" role="dialog" aria-modal="true" aria-label="AI reading">
                        <div class="bf-drawer__h">
                            <div class="bf-drawer__top"><span class="bf-k">"AI reading · from the figures on this page"</span>
                                <button type="button" class="bf-x" aria-label="Close" on:click=move |_| reading.set(false)>"×"</button></div>
                            <h2>"What the numbers say"</h2>
                        </div>
                        <div class="bf-drawer__b rv-readings">
                            <h3>"Where to start"</h3>
                            <Summarise kind="priorities" search_id=id.clone()/>
                            <h3>"Phrases: intent, competition, trend"</h3>
                            <Summarise kind="phrases" search_id=id.clone()/>
                            <h3>"On YouTube"</h3>
                            <Summarise kind="youtube" search_id=id.clone()/>
                            <h3>"Answer engine"</h3>
                            <Summarise kind="answers" search_id=id.clone()/>
                        </div>
                    </aside>
                }
            })}
        </div>
    }
}

/// The groups as a short list when there are too few phrases for wheels
#[component]
fn GroupList(groups: Vec<(Category, Vec<crate::domain::ModifierGroup>)>) -> impl IntoView {
    view! {
        <section class="bf-card bf-rc rv-groups">
            <h3>"Groups" <span class="bf-k">{format!("wheels appear from {WHEEL_FROM} phrases")}</span></h3>
            {groups.into_iter().map(|(cat, gs)| view! {
                <div class="rv-grp">
                    <span class="rv-grp__c">{cat.label()}</span>
                    <span class="rv-grp__l">
                        {gs.into_iter().map(|(m, v)| {
                            let vol: i64 = v.iter().filter_map(|s| s.search_volume).sum();
                            view! { <span class="rv-chip">{capitalise(&m)}<em>{format!("{} · {}", v.len(), format_volume(vol))}</em></span> }
                        }).collect_view()}
                    </span>
                </div>
            }).collect_view()}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(text: &str, vol: i64, comp: i32, trend: Option<i32>) -> Suggestion {
        let mut x = Suggestion::new(text, "other", "");
        x.search_volume = Some(vol);
        x.competition = Some(comp);
        x.trend_yearly = trend;
        x
    }

    #[test]
    fn the_netflix_shape_reads_as_falling_quiet_and_unasked() {
        let items = vec![s("a 2025", 170, 0, Some(-75)), s("a na", 90, 9, Some(0)), s("a 2026", 50, 1, None)];
        let v = verdicts(&items);
        assert_eq!(v[0].title, "~310 searches / mo");
        assert_eq!(v[1].k, "bad");
        assert_eq!(v[1].title, "Falling -75%");
        assert_eq!(v[2].title, "Low competition");
        assert_eq!(v[2].sub, "paid 0–9 of 100");
        assert_eq!(v[3].title, "Nobody asks it");
    }
}
