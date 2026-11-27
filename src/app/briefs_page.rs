//! Content briefs, as a plan of work: grouped by the research each brief came
//! from, repeats of one topic folded into one row, and for each whether it is
//! written and whether Google's AI answer cites your site. Colour is used for
//! one thing only: orange where your site is missing from the AI answer.

use super::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BriefItem {
    pub id: String,
    pub topic: String,
    pub language: String,
    pub country: String,
    pub status: String,
    pub has_ai: bool,
    /// Your site is among the AI answer's sources
    pub cited: bool,
    pub questions: i32,
    /// Monthly questions put to AI assistants, summed over the brief's questions
    pub demand: i64,
    pub written: bool,
    /// How many briefs of this same topic there are, this one the newest
    pub runs: usize,
    pub research: Option<String>,
    pub search_id: Option<String>,
    pub age: String,
    /// 0..100 while the brief is built, and the step it is on
    pub progress: i16,
    pub stage: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BriefsOverview {
    pub items: Vec<BriefItem>,
    /// Briefs before folding repeats
    pub total: usize,
    pub site: String,
}

#[server(BriefsList, "/api")]
pub async fn briefs_overview() -> Result<BriefsOverview, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    let site: Option<String> = sqlx::query_scalar("select value from project_settings where project_id = $1 and key = 'domain'")
        .bind(project)
        .fetch_optional(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    let site = site.unwrap_or_default();
    type Row = (
        uuid::Uuid,
        String,
        String,
        String,
        String,
        bool,
        String,
        i32,
        i64,
        chrono::DateTime<chrono::Utc>,
        Option<String>,
        Option<uuid::Uuid>,
        bool,
        i16,
        Option<String>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select b.id, b.topic, b.language, b.country, b.status,
                b.ai_overview is not null,
                coalesce(b.ai_sources, '[]'::jsonb)::text,
                coalesce(jsonb_array_length(b.questions), 0),
                coalesce((select sum((v->>'ai')::bigint) from jsonb_each(coalesce(b.question_volumes, '{}'::jsonb)) t(k, v)), 0)::bigint,
                b.created_at, s.keyword, s.id,
                exists(select 1 from drafts d where d.brief_id = b.id and d.status = 'done'),
                b.progress, b.stage
           from briefs b left join searches s on s.id = b.search_id
          where b.project_id = $1
          order by b.created_at desc
          limit 1000",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    let total = rows.len();

    // Newest first, so the first brief of a topic is the one its row opens
    let mut items: Vec<BriefItem> = Vec::new();
    for r in rows {
        let sources: Vec<String> = serde_json::from_str(&r.6).unwrap_or_default();
        let cited = !site.is_empty() && sources.iter().any(|d| crate::aeo::normalise_domain(d) == site);
        let key = (r.1.trim().to_lowercase(), r.2.clone(), r.3.clone());
        if let Some(it) = items.iter_mut().find(|i| (i.topic.trim().to_lowercase(), i.language.clone(), i.country.clone()) == key) {
            it.runs += 1;
            it.written |= r.12;
            if it.research.is_none() {
                it.research = r.10;
                it.search_id = r.11.map(|u| u.to_string());
            }
            continue;
        }
        items.push(BriefItem {
            id: r.0.to_string(),
            topic: r.1,
            language: r.2,
            country: r.3,
            status: r.4,
            has_ai: r.5,
            cited,
            questions: r.7,
            demand: r.8,
            written: r.12,
            runs: 1,
            research: r.10,
            search_id: r.11.map(|u| u.to_string()),
            progress: r.13,
            stage: r.14,
            age: ssr::humanise_age(r.9),
        });
    }
    Ok(BriefsOverview { items, total, site })
}

#[derive(Clone, Copy, PartialEq)]
enum Filter {
    All,
    ToWrite,
    Written,
    NoAi,
}

fn passes(b: &BriefItem, f: Filter) -> bool {
    match f {
        Filter::All => true,
        Filter::ToWrite => b.status == "done" && !b.written,
        Filter::Written => b.written,
        Filter::NoAi => b.status == "done" && !b.has_ai,
    }
}

/// Groups by research, in the order their newest brief appears; briefs with
/// no research behind them go last
type Group = (Option<(String, Option<String>)>, Vec<BriefItem>);

fn grouped(items: Vec<BriefItem>) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    let mut loose: Vec<BriefItem> = Vec::new();
    for b in items {
        match b.research.clone() {
            Some(r) => {
                let key = r.trim().to_lowercase();
                match out.iter_mut().find(|g| g.0.as_ref().is_some_and(|(n, _)| n.trim().to_lowercase() == key)) {
                    Some(g) => g.1.push(b),
                    None => out.push((Some((r, b.search_id.clone())), vec![b])),
                }
            }
            None => loose.push(b),
        }
    }
    if !loose.is_empty() {
        out.push((None, loose));
    }
    out
}

#[component]
pub(super) fn BriefsPage() -> impl IntoView {
    // Groups folded shut, by key
    let folded = RwSignal::new(Vec::<String>::new());
    let tick = RwSignal::new(0u32);
    let data = Resource::new(move || tick.get(), |_| briefs_overview());
    let working = RwSignal::new(false);
    let filter = RwSignal::new(Filter::All);
    let query = RwSignal::new(String::new());
    Effect::new(move |_| {
        if let Some(Ok(o)) = data.get() {
            working.set(o.items.iter().any(|b| b.status == "pending" || b.status == "running"));
        }
    });
    #[cfg(feature = "hydrate")]
    {
        use leptos::leptos_dom::helpers::set_interval_with_handle;
        use std::time::Duration;
        if let Ok(handle) = set_interval_with_handle(
            move || {
                if working.get_untracked() {
                    tick.update(|t| *t += 1);
                }
            },
            Duration::from_millis(2000),
        ) {
            on_cleanup(move || handle.clear());
        }
    }

    view! {
        <div class="bl">
            <header class="gp-head">
                <h1>"Content briefs"</h1>
                <span class="bf-k">"One per topic to write: what Google answers, who it cites, the outline. Create them from a research result."</span>
            </header>
            // Transition so the list is not rebuilt on every poll
            <Transition fallback=move || view! { <p class="bf-empty">"Loading..."</p> }>
                {move || data.get().map(|res| match res {
                    Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                    Ok(o) if o.items.is_empty() => view! {
                        <p class="bf-card bf-empty gp-empty">"No briefs yet. Open a research result and tick the phrases to brief."</p>
                    }.into_any(),
                    Ok(o) => {
                        let topics = o.items.len();
                        let repeats = o.total - topics;
                        let written = o.items.iter().filter(|b| b.written).count();
                        let to_write = o.items.iter().filter(|b| passes(b, Filter::ToWrite)).count();
                        let no_ai = o.items.iter().filter(|b| passes(b, Filter::NoAi)).count();
                        let cited = o.items.iter().filter(|b| b.cited).count();
                        let with_ai = o.items.iter().filter(|b| b.has_ai).count();
                        let site = o.site.clone();
                        let busy: Vec<i16> = o.items.iter().filter(|b| b.status == "pending" || b.status == "running")
                            .map(|b| if b.status == "pending" { 0 } else { b.progress }).collect();
                        let items = StoredValue::new(o.items);
                        view! {
                            {(!busy.is_empty()).then(|| {
                                let n = busy.len();
                                let pct = busy.iter().map(|p| *p as i64).sum::<i64>() / n as i64;
                                view! {
                                    <section class="bf-card bl-busy">
                                        <span class="bl-pr__t"><span>{if n == 1 { "Building 1 brief".to_string() } else { format!("Building {n} briefs") }}<em>" · the page updates by itself"</em></span><b>{format!("{pct}%")}</b></span>
                                        <span class="bl-pr__bar"><i style=format!("width:{pct}%")></i></span>
                                    </section>
                                }
                            })}
                            <section class="bf-card bl-sum">
                                <div><b>{format!("{} briefs", o.total)}</b><span>{if repeats > 0 { format!("on {topics} topics, {repeats} repeats folded") } else { format!("on {topics} topics") }}</span></div>
                                <div><b>{format!("{written} written")}</b><span>{format!("{to_write} topics still to write")}</span></div>
                                <div><b>{format!("{cited} cited")}</b><span>{if site.is_empty() { "set your site to see this".to_string() } else { format!("{site} in {cited} of {with_ai} AI answers") }}</span></div>
                                <div><b>{format!("{no_ai} no AI answer")}</b><span>"classic ranking decides those"</span></div>
                            </section>
                            <section class="bf-card bl-table">
                                <div class="gp-bar">
                                    <div class="rs-seg" role="tablist" aria-label="Show">
                                        {[(Filter::All, "All", topics), (Filter::ToWrite, "To write", to_write), (Filter::Written, "Written", written), (Filter::NoAi, "No AI answer", no_ai)].into_iter().map(|(f, l, n)| view! {
                                            <button type="button" role="tab" class="rs-seg__o" aria-selected=move || (filter.get() == f).to_string()
                                                data-on=move || (filter.get() == f).then_some("") on:click=move |_| filter.set(f)>
                                                {l}" "<span class="rs-n">{n}</span>
                                            </button>
                                        }).collect_view()}
                                    </div>
                                    <input class="rs-filter" type="search" placeholder="Search briefs" aria-label="Search briefs"
                                        prop:value=move || query.get() on:input=move |e| query.set(event_target_value(&e))/>
                                </div>
                                <div class="bl-row bl-row--h"><span>"Brief"</span><span>"Questions"</span><span>"Google's AI answer"</span><span>"Draft"</span><span>"Created"</span><span>"Research"</span></div>
                                {move || {
                                    let q = query.get().trim().to_lowercase();
                                    let f = filter.get();
                                    let shown: Vec<BriefItem> = items.with_value(|l| l.iter().filter(|b| passes(b, f) && (q.is_empty() || b.topic.to_lowercase().contains(&q))).cloned().collect());
                                    if shown.is_empty() {
                                        return view! { <p class="bf-empty">"No briefs match."</p> }.into_any();
                                    }
                                    grouped(shown).into_iter().map(|(g, list)| {
                                        let n = list.len();
                                        let (name, meta, sid) = match g {
                                            Some((name, sid)) => (name, format!("research · {} {}", n, if n == 1 { "brief" } else { "briefs" }), sid),
                                            None => ("Other briefs".to_string(), "not created from a research result".to_string(), None),
                                        };
                                        let key = name.trim().to_lowercase();
                                        let k1 = key.clone();
                                        let k2 = key.clone();
                                        let open_s = Signal::derive(move || !folded.with(|f| f.contains(&k1)));
                                        let is_open = move || open_s.get();
                                        view! {
                                            <div class="bl-grp" data-folded=move || (!is_open()).then_some("")>
                                                <button type="button" class="bl-grp__t" aria-expanded=move || is_open().to_string()
                                                    title=move || if is_open() { "Fold this group" } else { "Unfold this group" }
                                                    on:click=move |_| folded.update(|f| if let Some(i) = f.iter().position(|x| *x == k2) { f.remove(i); } else { f.push(k2.clone()); })>
                                                    <svg class="bl-grp__chev" viewBox="0 0 16 16" width="14" height="14" aria-hidden="true"><path d="M4 6l4 4 4-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"/></svg>
                                                    <b>{name}</b><span>{meta}</span>
                                                </button>
                                                {sid.map(|s| view! { <A href=format!("/search/{s}") attr:class="bl-grp__a">"Open research"<span aria-hidden="true">"›"</span></A> })}
                                            </div>
                                            <div class="bl-rows" data-folded=move || folded.with(|f| f.contains(&key)).then_some("")><div>
                                            {list.into_iter().map(|b| {
                                                let href = format!("/brief/{}", b.id);
                                                let (k, label) = if b.status != "done" {
                                                    ("none", b.status.clone())
                                                } else if b.cited {
                                                    ("ok", "Cited".to_string())
                                                } else if b.has_ai {
                                                    ("bad", "Not cited".to_string())
                                                } else {
                                                    ("none", "No AI answer".to_string())
                                                };
                                                let qs = match (b.questions, b.demand) {
                                                    (0, _) => "–".to_string(),
                                                    (q, 0) => q.to_string(),
                                                    (q, d) => format!("{q} · {} / mo", format_volume(d)),
                                                };
                                                view! {
                                                    <A href=href.clone() attr:class="bl-row">
                                                        <span class="bl-t"><span>{b.topic.clone()}</span>{(b.runs > 1).then(|| view! { <em>{format!("×{}", b.runs)}</em> })}</span>
                                                        <span class="bl-n">{qs}</span>
                                                        {if b.status == "pending" || b.status == "running" {
                                                            let pct = if b.status == "pending" { 0 } else { b.progress.clamp(3, 99) };
                                                            let stage = if b.status == "pending" { "Queued".to_string() } else { b.stage.clone().unwrap_or_else(|| "Working".into()) };
                                                            let stage_t = stage.clone();
                                                            view! {
                                                                <span class="bl-pr" title=stage_t data-wait=(b.status == "pending").then_some("")>
                                                                    <span class="bl-pr__t"><span>{stage}</span><b>{format!("{pct}%")}</b></span>
                                                                    <span class="bl-pr__bar"><i style=format!("width:{pct}%")></i></span>
                                                                </span>
                                                            }.into_any()
                                                        } else {
                                                            view! { <span class="bl-st" data-k=k><i></i>{label}</span> }.into_any()
                                                        }}
                                                        <span class="bl-wr" data-on=b.written.then_some("")>
                                                            {if b.written {
                                                                view! { "✓ Written" }.into_any()
                                                            } else if b.status == "done" {
                                                                view! { <span class="bl-wr__no">"Not written"</span><span class="bl-wr__go">"Write ›"</span> }.into_any()
                                                            } else {
                                                                view! { "–" }.into_any()
                                                            }}
                                                        </span>
                                                        <span class="bl-d">{b.age.clone()}</span>
                                                    </A>
                                                }
                                            }).collect_view()}
                                            </div></div>
                                        }
                                    }).collect_view().into_any()
                                }}
                            </section>
                        }.into_any()
                    }
                })}
            </Transition>
        </div>
    }
}
