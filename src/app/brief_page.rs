//! The content brief page, laid out as a plan with its evidence.
//!
//! The question a brief answers is "what do I write, and is it worth it".
//! So the page opens with three verdicts (can the top 10 be taken, does
//! Google's AI answer quote you, is there demand), then the suggested outline
//! with the write buttons under it, and beside it the evidence each verdict
//! rests on. Long material (the AI answer, an assistant's reply) opens in a
//! drawer instead of filling the page. On a phone the plan and the evidence
//! are two tabs and the write buttons stay at the foot of the plan.

use super::*;
use crate::domain::{Brief, CitationRecord, Draft};

/// Writing state shared by the plan's buttons and the drafts under it.
#[derive(Clone, Copy)]
struct WriteCtx {
    enabled: Resource<Result<bool, ServerFnError>>,
    action: ServerAction<WriteDraft>,
    drafts: Resource<Result<Vec<Draft>, ServerFnError>>,
    working: RwSignal<bool>,
}

fn write_ctx(brief_id: String) -> WriteCtx {
    let enabled = Resource::new(|| (), |_| writing_enabled());
    let action = ServerAction::<WriteDraft>::new();
    let tick = RwSignal::new(0u32);
    let drafts = Resource::new(
        move || (brief_id.clone(), tick.get(), action.version().get()),
        |(id, _, _)| list_drafts(id),
    );
    let working = RwSignal::new(false);
    Effect::new(move |_| {
        if let Some(Ok(list)) = drafts.get() {
            working.set(list.iter().any(|d| d.status == "pending" || d.status == "running"));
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
            Duration::from_millis(3000),
        ) {
            on_cleanup(move || handle.clear());
        }
    }
    WriteCtx { enabled, action, drafts, working }
}

/// What opens in the drawer
#[derive(Clone, Copy, PartialEq)]
enum Drawer {
    Overview,
    Assistant(usize),
}

/// A paragraph of an answer: items get a bold first line and a number
struct Block {
    head: Option<String>,
    body: String,
}

/// Google's answers arrive as plain text where an item's title and its
/// details are glued ("…1959)Reżyseria: Billy Wilder"). Paragraphs are split
/// on blank lines; a paragraph of two or more lines is an item whose first
/// line is its title.
fn answer_blocks(text: &str) -> Vec<Block> {
    let unglue = |s: &str| {
        let mut out = String::new();
        let mut prev = ' ';
        for ch in s.chars() {
            if prev == ')' && ch.is_uppercase() {
                out.push_str(" · ");
            }
            out.push(ch);
            prev = ch;
        }
        out
    };
    let paras: Vec<Vec<&str>> = text
        .split("\n\n")
        .map(|p| p.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>())
        .filter(|p| !p.is_empty())
        .collect();
    // Items share one shape (title line + details); an intro or a closing
    // question block with another line count stays a plain paragraph.
    let mut counts = std::collections::HashMap::new();
    for p in paras.iter().filter(|p| p.len() >= 2) {
        *counts.entry(p.len()).or_insert(0usize) += 1;
    }
    let shape = counts.into_iter().max_by_key(|(n, c)| (*c, std::cmp::Reverse(*n))).map(|(n, _)| n);
    paras
        .into_iter()
        .map(|lines| {
            if Some(lines.len()) == shape {
                Block { head: Some(unglue(lines[0])), body: lines[1..].join(" ") }
            } else {
                Block { head: None, body: unglue(&lines.join(" ")) }
            }
        })
        .collect()
}

/// A page's headings without the noise of forums and feeds: a heading that
/// repeats three times or more is a username or a widget, not a section.
fn clean_outline(h: &[crate::domain::Heading]) -> Vec<crate::domain::Heading> {
    let mut seen = std::collections::HashMap::new();
    for x in h {
        *seen.entry(x.title.trim().to_lowercase()).or_insert(0usize) += 1;
    }
    let mut out: Vec<crate::domain::Heading> = Vec::new();
    for x in h {
        let k = x.title.trim().to_lowercase();
        if seen.get(&k).copied().unwrap_or(0) >= 3 || out.iter().any(|o| o.title.trim().to_lowercase() == k) {
            continue;
        }
        out.push(x.clone());
    }
    out
}

/// "Znacie jakieś fajne komedie? - Zapytaj.onet.pl -" loses its trailing dashes
fn clean_title(t: &str) -> String {
    t.trim().trim_end_matches(|c: char| c == '-' || c == '|' || c == '–' || c.is_whitespace()).to_string()
}

fn bare(domain: &str) -> String {
    domain.trim_start_matches("www.").to_string()
}

fn standing_line(c: &CitationRecord, sources: usize) -> (&'static str, String, String) {
    if c.cited {
        ("ok", "Cited by Google's AI".into(), format!("{}, source {} of {sources}", c.domain, c.citation_rank.unwrap_or(0)))
    } else {
        ("bad", "Not cited by Google's AI".into(), format!("{} is in none of its {sources} sources", c.domain))
    }
}

#[component]
pub(super) fn BriefView(brief: Brief) -> impl IntoView {
    let running = brief.status == "pending" || brief.status == "running";
    let ready = brief.status == "done";
    let market = format!("{}-{}", brief.language, brief.country);
    let outline = brief.outline();
    let w = write_ctx(brief.id.clone());
    let mine = Resource::new(
        {
            let id = brief.id.clone();
            move || id.clone()
        },
        my_standing,
    );
    let drawer = RwSignal::new(None::<Drawer>);
    let tab = RwSignal::new("plan");
    let sources = brief.ai_sources.len();
    let has_overview = brief.ai_overview.is_some();
    let md_href = format!("/export/brief/{}.md", brief.id);
    let prompt_href = format!("/export/brief/{}.txt", brief.id);
    name_page(brief.topic.clone());

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        use wasm_bindgen::{closure::Closure, JsCast};
        if drawer.get().is_none() {
            return;
        }
        let Some(win) = web_sys::window() else { return };
        let cb = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(move |e: web_sys::KeyboardEvent| {
            if e.key() == "Escape" {
                drawer.set(None);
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

    // ---- the three verdicts
    let competition = match brief.difficulty() {
        Some(d) => {
            let k = match d {
                crate::domain::Difficulty::Entrenched => "bad",
                crate::domain::Difficulty::Contested => "mid",
                crate::domain::Difficulty::Open => "ok",
            };
            let m = brief.median_domain_rank().unwrap_or(0);
            (k, format!("{} top 10", d.label()), format!("Median authority {m} / 1000"))
        }
        None => ("none", "Competition not measured".into(), "No authority data for these pages".into()),
    };
    let questions = brief.questions_by_volume();
    let asked: i64 = questions.iter().filter_map(|(_, v)| v.ai).sum();
    let with_demand = outline.sections.iter().filter(|s| !s.gap).count();
    let demand = if with_demand > 0 {
        ("ok", format!("{with_demand} questions with demand"), format!("{asked} AI asks a month across {} questions", questions.len()))
    } else if questions.is_empty() {
        ("none", "No questions found".into(), "People Also Ask was empty".into())
    } else {
        ("none", "No measured demand".into(), format!("{} questions, none measured", questions.len()))
    };

    // ---- who ranks, one row per domain in Google order
    let mut ranks: Vec<(String, Vec<i32>, Option<i32>)> = Vec::new();
    let mut comps = brief.competitors.clone();
    comps.sort_by_key(|c| c.rank);
    for c in &comps {
        let d = bare(&c.domain);
        match ranks.iter_mut().find(|r| r.0 == d) {
            Some(r) => r.1.push(c.rank),
            None => ranks.push((d, vec![c.rank], c.domain_rank)),
        }
    }
    let ranked_domains: Vec<String> = ranks.iter().map(|r| r.0.clone()).collect();

    // ---- pages in the top 10, grouped the same way
    let mut pages: Vec<(Vec<i32>, crate::domain::Competitor)> = Vec::new();
    for c in comps {
        match pages.iter_mut().find(|p| bare(&p.1.domain) == bare(&c.domain)) {
            Some(p) => p.0.push(c.rank),
            None => pages.push((vec![c.rank], c)),
        }
    }
    let unreadable = pages.iter().filter(|p| clean_outline(&p.1.headings).is_empty()).count();
    let open_page = RwSignal::new(None::<usize>);

    let named = brief.ai_overview.as_ref().map(|text| {
        let mut domains = brief.ai_sources.clone();
        domains.extend(brief.competitors.iter().map(|c| c.domain.clone()));
        crate::aeo::mentions::brands_in(text, &domains)
    }).unwrap_or_default();
    let common = brief.common_sections();
    let advice = brief.format_advice();
    let n_sections = outline.sections.len();
    let n_faq = outline.faq.len();
    let has_questions = !brief.questions.is_empty();
    let brief_id = brief.id.clone();
    let blocks = brief.ai_overview.as_deref().map(answer_blocks).unwrap_or_default();
    let answers = brief.ai_answers.clone();
    let answers_d = answers.clone();
    let ai_sources = brief.ai_sources.clone();
    let ai_sources_d = ai_sources.clone();

    let verdict = |(k, t, s): (&'static str, String, String)| view! {
        <div class="bf-verdict"><i class="bf-dot" data-k=k></i><b>{t}</b><span>{s}</span></div>
    };

    view! {
        <div class="bf">
            <header class="bf-head">
                <div class="bf-head__l">
                    <span class="bf-k">
                        "Content brief · " {format!("{} / {}", brief.language.to_uppercase(), brief.country.to_uppercase())}
                        {(brief.status != "done").then(|| view! { " · " <span class=format!("badge badge-{}", brief.status)>{brief.status.clone()}</span> })}
                    </span>
                    <h1>{brief.topic.clone()}</h1>
                </div>
                <details class="bf-export">
                    <summary>"Export"</summary>
                    <div class="bf-export__menu">
                        <a href=prompt_href download>"Writing prompt (.txt)"</a>
                        <a href=md_href download>"Brief (.md)"</a>
                        <CopyRich markdown=crate::domain::brief_markdown(&brief) label="Copy for Docs"/>
                    </div>
                </details>
            </header>
            {brief.error.clone().map(|e| view! { <p class="error">{e}</p> })}
            {running.then(|| view! { <p class="working">"Researching, this page refreshes automatically..."</p> })}

            <section class="bf-card bf-verdicts">
                {verdict(competition)}
                {if has_overview {
                    view! {
                        <Suspense fallback=move || view! { <div class="bf-verdict"><i class="bf-dot" data-k="none"></i><b>"Google's AI answer"</b><span>"Checking your site..."</span></div> }>
                            {move || mine.get().map(|r| {
                                let line = match r.ok().flatten() {
                                    Some(c) => standing_line(&c, sources),
                                    None => ("none", format!("AI answer quotes {sources} sites"), "Set your site to see if you are one".to_string()),
                                };
                                verdict(line)
                            })}
                        </Suspense>
                    }.into_any()
                } else {
                    verdict(("none", "No AI answer shown".into(), "Google showed none for this topic".into())).into_any()
                }}
                {verdict(demand)}
            </section>

            <div class="bf-tabs" role="tablist" aria-label="Brief">
                <button type="button" role="tab" aria-selected=move || (tab.get() == "plan").to_string() on:click=move |_| tab.set("plan")>"Plan"</button>
                <button type="button" role="tab" aria-selected=move || (tab.get() == "evidence").to_string() on:click=move |_| tab.set("evidence")>"Evidence"</button>
            </div>

            <div class="bf-split" data-tab=move || tab.get()>
                <div class="bf-col bf-col--plan">
                    <section class="bf-card bf-plan">
                        <div class="bf-plan__h">
                            <h2>"Article outline"</h2>
                            <span class="bf-k">"from the questions, their demand and what the AI answer leaves out"</span>
                        </div>
                        {advice.map(|a| view! { <p class="bf-advice"><b>{a.headline}</b>" "{a.detail}</p> })}
                        <div class="bf-h1"><span class="bf-tag">"H1"</span>{outline.h1.clone()}</div>
                        {outline.sections.iter().map(|s| view! {
                            <div class="bf-sec" data-gap=s.gap.then_some("")>
                                <span class="bf-tag">"H2"</span>
                                <div><div class="bf-sec__t">{s.title.clone()}</div><div class="bf-sec__n">{s.note.clone()}</div></div>
                                <span class="bf-sec__d">{s.ai.map(|n| format!("AI {}", format_volume(n)))}</span>
                            </div>
                        }).collect_view()}
                        {(!outline.faq.is_empty()).then(|| view! {
                            <div class="bf-sec">
                                <span class="bf-tag">"FAQ"</span>
                                <div>
                                    <div class="bf-sec__t">{format!("{} more questions as short answers", outline.faq.len())}</div>
                                    <div class="bf-faq">
                                        {outline.faq.iter().map(|(q, ai)| {
                                            let q = q.clone();
                                            let m = market.clone();
                                            view! {
                                                <div class="bf-faq__q">
                                                    <span>{q.clone()}</span>
                                                    <span class="bf-faq__v">{ai.map(format_volume)}</span>
                                                    <span class="bf-faq__act"><ResearchButton topic=q market=m kind="brief"/></span>
                                                </div>
                                            }
                                        }).collect_view()}
                                    </div>
                                </div>
                                <span></span>
                            </div>
                        })}
                        {(n_sections == 0 && n_faq == 0).then(|| view! {
                            <p class="bf-empty">"No questions to build an outline from yet."</p>
                        })}
                        <div class="bf-plan__foot">
                            <span>{format!("{n_sections} sections")}{(n_faq > 0).then(|| format!(" · FAQ of {n_faq}"))}</span>
                            <WriteButtons w=w brief_id=brief_id.clone() ready=ready has_questions=has_questions/>
                        </div>
                    </section>
                    <DraftList w=w/>
            {(!pages.is_empty()).then(|| view! {
                <section class="bf-card bf-pages">
                    <div class="bf-pages__h">
                        <h2>"Pages in the top 10"</h2>
                        <span class="bf-k">{format!("{} · {} could be read", if pages.len() == 1 { "1 page".to_string() } else { format!("{} pages", pages.len()) }, pages.len() - unreadable)}</span>
                    </div>
                    <div class="bf-pg bf-pg--head"><span>"#"</span><span>"Page"</span><span>"Authority"</span><span>"Structure"</span></div>
                    {pages.into_iter().enumerate().map(|(i, (rs, c))| {
                        let headings = clean_outline(&c.headings);
                        let readable = !headings.is_empty();
                        // One domain can hold most of the top 10; show where it starts
                        let ranks = match rs.len() {
                            0..=2 => rs.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(" · "),
                            n => format!("{} · +{}", rs[0], n - 1),
                        };
                        let pct = c.domain_rank.map_or(0, |v| v / 10);
                        let n = headings.len();
                        let label = if n == 1 { "1 heading".to_string() } else { format!("{n} headings") };
                        view! {
                            <div class="bf-pg" data-open=move || (open_page.get() == Some(i)).then_some("")>
                                <span class="bf-pg__r">{ranks}</span>
                                <span class="bf-pg__t">
                                    <a href=c.url.clone() target="_blank" rel="noreferrer">{c.title.as_deref().map(clean_title).unwrap_or_else(|| bare(&c.domain))}</a>
                                    <small>{bare(&c.domain)}</small>
                                </span>
                                <span class="bf-pg__a"><span class="bf-bar"><i style=format!("width:{pct}%")></i></span><span>{c.domain_rank.map(|v| v.to_string()).unwrap_or_else(|| "–".into())}</span></span>
                                {if readable {
                                    view! {
                                        <button type="button" class="bf-pg__o" on:click=move |_| open_page.update(|o| *o = if *o == Some(i) { None } else { Some(i) })>
                                            {label.clone()}" "<span aria-hidden="true">{move || if open_page.get() == Some(i) { "⌃" } else { "⌄" }}</span>
                                        </button>
                                    }.into_any()
                                } else {
                                    view! { <span class="bf-pg__o bf-dim">"Not readable"</span> }.into_any()
                                }}
                                {move || (open_page.get() == Some(i)).then(|| view! {
                                    <ul class="bf-outline">
                                        {headings.iter().take(14).map(|h| view! {
                                            <li data-l=h.level><i>{format!("H{}", h.level)}</i>{h.title.clone()}</li>
                                        }).collect_view()}
                                    </ul>
                                })}
                            </div>
                        }
                    }).collect_view()}
                </section>
            })}

                </div>

                <aside class="bf-col bf-col--ev">
                    {(!ranks.is_empty()).then(|| {
                        let ranked_domains = ranked_domains.clone();
                        view! {
                            <section class="bf-card bf-rc">
                                <h3>"Who ranks" <span class="bf-k">"Google position · authority"</span></h3>
                                {ranks.iter().take(6).map(|(d, rs, da)| {
                                    let first = rs.first().copied().unwrap_or(0);
                                    let also = (rs.len() > 1).then(|| format!(" also #{}", rs[1..].iter().map(|r| r.to_string()).collect::<Vec<_>>().join(", #")));
                                    let pct = da.map_or(0, |v| v / 10);
                                    view! {
                                        <div class="bf-dom">
                                            <span class="bf-dom__i">{first}</span>
                                            <span class="bf-dom__d">{d.clone()}<span class="bf-dim">{also}</span></span>
                                            <span class="bf-bar"><i style=format!("width:{pct}%")></i></span>
                                            <span class="bf-dom__n">{da.map(|v| v.to_string()).unwrap_or_else(|| "–".into())}</span>
                                        </div>
                                    }
                                }).collect_view()}
                                <Suspense fallback=|| ()>
                                    {move || mine.get().and_then(|r| r.ok()).flatten().map(|c| {
                                        let d = bare(&c.domain);
                                        let listed = ranked_domains.contains(&d);
                                        (!listed).then(|| view! {
                                            <div class="bf-dom" data-you="">
                                                <span class="bf-dom__i">{c.organic_rank.map(|r| r.to_string()).unwrap_or_else(|| "–".into())}</span>
                                                <span class="bf-dom__d">{d}</span>
                                                <span class="bf-dom__note">{if c.organic_rank.is_some() { "your page" } else { "not in top 10" }}</span>
                                                <span></span>
                                            </div>
                                        })
                                    })}
                                </Suspense>
                            </section>
                        }
                    })}

                    {if has_overview {
                        let n_items = blocks.iter().filter(|b| b.head.is_some()).count();
                        view! {
                            <section class="bf-card bf-rc">
                                <h3>"Google's AI answer quotes" <span class="bf-k">{sources}</span></h3>
                                <div class="bf-chips">
                                    {ai_sources.iter().map(|d| view! { <span class="bf-chip">{bare(d)}</span> }).collect_view()}
                                    <Suspense fallback=|| ()>
                                        {move || mine.get().and_then(|r| r.ok()).flatten().map(|c| view! {
                                            <span class="bf-chip" data-you=(!c.cited).then_some("") data-ok=c.cited.then_some("")>
                                                {format!("{} · {}", bare(&c.domain), if c.cited { "quoted" } else { "not quoted" })}
                                            </span>
                                        })}
                                    </Suspense>
                                </div>
                                {(!named.is_empty()).then(|| view! {
                                    <p class="bf-p">"Named in it: "{named.iter().map(|(b, n)| format!("{b} {n}×")).collect::<Vec<_>>().join(", ")}</p>
                                })}
                                <button type="button" class="bf-link" on:click=move |_| drawer.set(Some(Drawer::Overview))>
                                    {match n_items {
                                        0 => "Read the answer ›".to_string(),
                                        1 => "Read the answer, 1 point ›".to_string(),
                                        n => format!("Read the answer, {n} points ›"),
                                    }}
                                </button>
                            </section>
                        }.into_any()
                    } else if !running {
                        view! {
                            <section class="bf-card bf-rc">
                                <h3>"No AI answer"</h3>
                                <p class="bf-p">"Google did not show an AI overview when this brief was fetched (tried 3 times). It shows one inconsistently, so another try may get it."</p>
                                <RetryBrief topic=brief.topic.clone() market=market.clone()/>
                            </section>
                        }.into_any()
                    } else {
                        ().into_any()
                    }}

                    {(!answers.is_empty()).then(|| view! {
                        <section class="bf-card bf-rc">
                            <h3>"Assistants already reply" <span class="bf-k">{answers.len()}</span></h3>
                            <p class="bf-p">"A reader who asked Perplexity has been told this already; the page has to carry more."</p>
                            {answers.iter().enumerate().map(|(i, a)| {
                                let doms: Vec<String> = a.domains.iter().map(|d| bare(d)).collect();
                                let more = doms.len().saturating_sub(2);
                                let shown = doms.iter().take(2).cloned().collect::<Vec<_>>().join(", ");
                                view! {
                                    <button type="button" class="bf-ask" on:click=move |_| drawer.set(Some(Drawer::Assistant(i)))>
                                        <span>{a.question.clone()}</span>
                                        <small>{shown}{(more > 0).then(|| format!(" +{more}"))}</small>
                                    </button>
                                }
                            }).collect_view()}
                        </section>
                    })}

                    {ready.then(|| view! { <SiteCheck brief_id=brief.id.clone()/> })}

                    {(!common.is_empty()).then(|| view! {
                        <section class="bf-card bf-rc">
                            <h3>"Ground the ranking pages share" <span class="bf-k">{common.len()}</span></h3>
                            {common.iter().take(6).map(|(t, n)| view! {
                                <div class="bf-row"><span>{t.clone()}</span><span class="bf-dim">{format!("{n} pages")}</span></div>
                            }).collect_view()}
                        </section>
                    })}

                    {(!brief.related.is_empty()).then(|| view! {
                        <section class="bf-card bf-rc">
                            <h3>"Research next" <span class="bf-k">{brief.related.len()}</span></h3>
                            {brief.related.iter().take(6).map(|r| {
                                let r = r.clone();
                                let m = market.clone();
                                view! { <div class="bf-row"><span>{r.clone()}</span><ResearchButton topic=r market=m kind="search"/></div> }
                            }).collect_view()}
                        </section>
                    })}
                </aside>
            </div>

            {move || drawer.get().map(|d| {
                let (kicker, title, body, chips): (String, String, AnyView, Vec<String>) = match d {
                    Drawer::Overview => {
                        let items = blocks.iter().filter(|b| b.head.is_some()).count();
                        let mut n = 0;
                        let body = blocks.iter().map(|b| match &b.head {
                            Some(h) => {
                                n += 1;
                                view! {
                                    <div class="bf-item"><span class="bf-item__n">{format!("{n:02}")}</span>
                                        <div><b>{h.clone()}</b><p>{b.body.clone()}</p></div></div>
                                }.into_any()
                            }
                            None => view! { <p class="bf-para">{b.body.clone()}</p> }.into_any(),
                        }).collect_view().into_any();
                        ("Google's AI answer".into(), if items > 0 { if items == 1 { "1 point, shown above the results".to_string() } else { format!("{items} points, shown above the results") } } else { "Shown above the results".into() }, body, ai_sources_d.clone())
                    }
                    Drawer::Assistant(i) => match answers_d.get(i) {
                        Some(a) => {
                            let body = answer_blocks(&a.answer).into_iter().map(|b| view! {
                                <p class="bf-para">{b.head.map(|h| view! { <b>{h}" "</b> })}{b.body}</p>
                            }).collect_view().into_any();
                            ("Perplexity answers".into(), a.question.clone(), body, a.domains.clone())
                        }
                        None => ("".into(), "".into(), ().into_any(), vec![]),
                    },
                };
                let label = title.clone();
                view! {
                    <div class="bf-scrim" on:click=move |_| drawer.set(None)></div>
                    <aside class="bf-drawer" role="dialog" aria-modal="true" aria-label=label>
                        <div class="bf-drawer__h">
                            <div class="bf-drawer__top"><span class="bf-k">{kicker}</span>
                                <button type="button" class="bf-x" aria-label="Close" on:click=move |_| drawer.set(None)>"×"</button></div>
                            <h2>{title}</h2>
                            {(d == Drawer::Overview).then(|| view! {
                                <Suspense fallback=|| ()>
                                    {move || mine.get().and_then(|r| r.ok()).flatten().map(|c| view! {
                                        <span class=if c.cited { "bf-pill bf-pill--ok" } else { "bf-pill bf-pill--bad" }>
                                            {format!("{} {}", bare(&c.domain), if c.cited { "quoted" } else { "not quoted" })}
                                        </span>
                                    })}
                                </Suspense>
                            })}
                        </div>
                        <div class="bf-drawer__b">{body}</div>
                        {(!chips.is_empty()).then(|| view! {
                            <div class="bf-drawer__f"><b>"Quotes"</b>
                                {chips.into_iter().map(|c| view! { <span class="bf-chip">{bare(&c)}</span> }).collect_view()}
                            </div>
                        })}
                    </aside>
                }
            })}
        </div>
    }
}

#[component]
fn WriteButtons(w: WriteCtx, brief_id: String, ready: bool, has_questions: bool) -> impl IntoView {
    let WriteCtx { enabled, action, working, .. } = w;
    let busy = move || action.pending().get() || working.get();
    view! {
        <Transition fallback=|| ()>
            {move || enabled.get().and_then(|r| r.ok()).map(|on| {
                if !on {
                    return view! { <span class="bf-k">"Writing is off on this server"</span> }.into_any();
                }
                if !ready {
                    return view! { <span class="bf-k">"Available once the research finishes"</span> }.into_any();
                }
                let id = brief_id.clone();
                let faq_id = brief_id.clone();
                view! {
                    <div class="bf-write">
                        {has_questions.then(|| view! {
                            <ActionForm action=action>
                                <input type="hidden" name="brief_id" value=faq_id/>
                                <input type="hidden" name="kind" value="faq"/>
                                <button type="submit" class="bf-btn" disabled=busy>"Write FAQ only"</button>
                            </ActionForm>
                        })}
                        <ActionForm action=action>
                            <input type="hidden" name="brief_id" value=id/>
                            <input type="hidden" name="kind" value="article"/>
                            <button type="submit" class="bf-btn bf-btn--primary" disabled=busy>
                                {move || if busy() { "Writing..." } else { "Write the article" }}
                            </button>
                        </ActionForm>
                    </div>
                }.into_any()
            })}
        </Transition>
        {move || action.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}
    }
}

#[component]
fn DraftList(w: WriteCtx) -> impl IntoView {
    let drafts = w.drafts;
    view! {
        // Transition, not Suspense: polling every 3s while a draft is being
        // written must not tear the list down and throw the reader to the top.
        <Transition fallback=|| ()>
            {move || drafts.get().and_then(|r| r.ok()).filter(|l| !l.is_empty()).map(|list| view! {
                <section class="bf-card bf-drafts">
                    <h2>"Drafts" <span class="bf-k">{list.len()}</span></h2>
                    // Only the newest draft is expanded; several full articles at
                    // once buried everything under them.
                    {list.into_iter().enumerate().map(|(i, d)| view! { <DraftView draft=d open=i == 0/> }).collect_view()}
                </section>
            })}
        </Transition>
    }
}

/// Check any other site against this topic's AI answer
#[component]
fn SiteCheck(brief_id: String) -> impl IntoView {
    let action = ServerAction::<CheckCitation>::new();
    view! {
        <section class="bf-card bf-rc">
            <h3>"Check another site"</h3>
            <p class="bf-p">"Each check is saved, so running the research again later shows whether anything moved."</p>
            <ActionForm action=action attr:class="bf-check">
                <input type="hidden" name="brief_id" value=brief_id/>
                <input type="text" name="domain" placeholder="kawa.pl" autocomplete="off" aria-label="Site to check"/>
                <button type="submit" class="bf-btn" disabled=move || action.pending().get()>
                    {move || if action.pending().get() { "Checking..." } else { "Check" }}
                </button>
            </ActionForm>
            {move || action.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}
            {move || action.value().get().and_then(|r| r.ok()).map(|history| {
                let latest = history.first().cloned();
                view! {
                    {latest.map(|c| {
                        let verdict = if c.cited {
                            format!("{}: cited by the AI answer (source {}).", c.domain, c.citation_rank.unwrap_or(0))
                        } else if let Some(r) = c.organic_rank {
                            format!("{}: ranking at {r} but not cited. The page is found, its answers are not quoted.", c.domain)
                        } else {
                            format!("{}: not in the top results. Citation almost always follows ranking.", c.domain)
                        };
                        view! {
                            <p class=if c.cited { "bf-res bf-res--ok" } else { "bf-res" }>{verdict}</p>
                            <p class="bf-p">{mention_line(c.mentions)}</p>
                        }
                    })}
                    {(history.len() > 1).then(|| view! {
                        <div class="bf-hist">
                            {history.into_iter().skip(1).take(5).map(|h| view! {
                                <div class="bf-row"><span>{h.created_at}</span><span class="bf-dim">{if h.cited { "cited" } else { "not cited" }}{format!(" · named {}×", h.mentions)}</span></div>
                            }).collect_view()}
                        </div>
                    })}
                }
            })}
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::answer_blocks;

    #[test]
    fn items_get_their_first_line_as_title_and_glued_details_split() {
        let text = "Oto zestawienie :\n\nMiś (1980)Reżyseria: Stanisław Bareja\nDlaczego warto: Klasyk.\n\nSeksmisja (1983)Reżyseria: Juliusz Machulski\nDlaczego warto: Kult.\n\nWolisz klasykę?\nPolskie?\nCzy zagraniczne?";
        let b = answer_blocks(text);
        assert_eq!(b.len(), 4);
        assert!(b[3].head.is_none(), "a closing block of another shape is not an item");
        assert!(b[0].head.is_none());
        assert_eq!(b[1].head.as_deref(), Some("Miś (1980) · Reżyseria: Stanisław Bareja"));
        assert_eq!(b[1].body, "Dlaczego warto: Klasyk.");
    }
}
