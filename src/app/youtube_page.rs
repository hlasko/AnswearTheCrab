//! Topics on YouTube, laid out like the keyword gap: comparisons as a list,
//! the open one beside it. Each topic is a mirrored bar, YouTube interest to
//! the left and Google's to the right, so where a topic lives reads at a
//! glance; one sentence above says which topics are for video. Runs of the
//! same set of topics in one market fold into one comparison, and a scaled
//! run lends its estimates to it.

use super::*;
use crate::domain::{YoutubeCompare, YoutubeCompareRow, MARKETS};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Lean {
    Video,
    Read,
    Both,
    Neither,
}

impl Lean {
    fn label(self) -> &'static str {
        match self {
            Lean::Video => "On video",
            Lean::Read => "Read",
            Lean::Both => "Both",
            Lean::Neither => "Neither",
        }
    }
    fn key(self) -> &'static str {
        match self {
            Lean::Video => "video",
            Lean::Neither => "none",
            _ => "read",
        }
    }
}

/// Each property has its own 100, so only the ratio between the two says
/// something: high YouTube, low Google is a topic people would rather watch
pub(super) fn lean(r: &YoutubeCompareRow) -> Lean {
    if r.youtube < 1.0 && r.web < 1.0 {
        Lean::Neither
    } else if r.youtube >= r.web * 1.5 {
        Lean::Video
    } else if r.web >= r.youtube * 1.5 {
        Lean::Read
    } else {
        Lean::Both
    }
}

/// One sentence on the set: which topics are for video and by how much
pub(super) fn verdict(rows: &[YoutubeCompareRow]) -> String {
    let video: Vec<&YoutubeCompareRow> = rows.iter().filter(|r| lean(r) == Lean::Video).collect();
    let read = rows.iter().filter(|r| lean(r) == Lean::Read).count();
    let both = rows.iter().filter(|r| lean(r) == Lean::Both).count();
    let rest = rows.len() - video.len();
    let tail = match (rest, read, both) {
        (0, _, _) => String::new(),
        (n, r, 0) if r == n => if n == 1 { " The other one is read, not watched.".into() } else { format!(" The other {n} are read, not watched.") },
        (n, _, b) if b == n => if n == 1 { " The other one lives on both.".into() } else { format!(" The other {n} live on both.") },
        _ => " The others are read or live on both.".into(),
    };
    match video.as_slice() {
        [] if read == rows.len() => "All read, not watched: none of these is a video topic.".into(),
        [] if both + read == rows.len() && both > 0 => "No video topic here: these live on both or are read.".into(),
        [] => "No video topic here.".into(),
        [one] => {
            let times = if one.web < 1.0 { "only on YouTube, barely searched on Google".to_string() } else { format!("{:.0}× more interest on YouTube than on Google", (one.youtube / one.web).round()) };
            format!("{} is a video topic: {times}.{tail}", one.keyword)
        }
        many => {
            let names = many.iter().map(|r| r.keyword.as_str()).collect::<Vec<_>>().join(", ");
            format!("{names} are video topics: more interest on YouTube than on Google.{tail}")
        }
    }
}

/// A set of topics in one market, newest run first, with the newest scaled
/// run's estimates when one exists
#[derive(Clone, Debug)]
pub(super) struct Group {
    pub run: YoutubeCompare,
    pub scaled: Option<YoutubeCompare>,
    pub runs: usize,
}

pub(super) fn groups(list: Vec<YoutubeCompare>) -> Vec<Group> {
    let key = |c: &YoutubeCompare| {
        let mut k: Vec<String> = c.rows.iter().map(|r| r.keyword.trim().to_lowercase()).collect();
        k.sort();
        (k, c.language.clone(), c.country.clone())
    };
    let mut out: Vec<Group> = Vec::new();
    for c in list {
        let has_est = c.rows.iter().any(|r| r.estimate.is_some());
        match out.iter_mut().find(|g| key(&g.run) == key(&c)) {
            Some(g) => {
                g.runs += 1;
                if g.scaled.is_none() && has_est {
                    g.scaled = Some(c);
                }
            }
            None => out.push(Group { scaled: has_est.then(|| c.clone()), run: c, runs: 1 }),
        }
    }
    out
}

fn estimate_for(g: &Group, keyword: &str) -> Option<i64> {
    g.scaled.as_ref()?.rows.iter().find(|r| r.keyword.eq_ignore_ascii_case(keyword))?.estimate
}

#[component]
pub(super) fn YoutubePage() -> impl IntoView {
    let run = ServerAction::<YoutubeCompareRun>::new();
    let history = Resource::new(move || run.version().get(), |_| list_youtube_compares());
    let picked = RwSignal::new(None::<String>);
    let tags = RwSignal::new(Vec::<String>::new());
    let draft = RwSignal::new(String::new());
    let market = RwSignal::new("pl-pl".to_string());

    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        if let Some(m) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item("atp.market").ok().flatten()) {
            market.set(m);
        }
    });
    Effect::new(move |_| {
        if run.version().get() > 0 {
            picked.set(None);
            tags.set(Vec::new());
        }
    });
    // Enter or a comma turns the text into a tag; up to five
    let commit = move || {
        let parts: Vec<String> = draft.get_untracked().split([',', '\n']).map(|t| t.trim().to_string()).filter(|t| !t.is_empty()).collect();
        if parts.is_empty() {
            return;
        }
        tags.update(|t| {
            for p in parts {
                if t.len() < 5 && !t.iter().any(|x| x.eq_ignore_ascii_case(&p)) {
                    t.push(p);
                }
            }
        });
        draft.set(String::new());
    };
    // The typed text counts too, so Compare works without pressing Enter first
    let topics = move || {
        let mut t = tags.get();
        let d = draft.get();
        let d = d.trim();
        if !d.is_empty() && t.len() < 5 && !t.iter().any(|x| x.eq_ignore_ascii_case(d)) {
            t.push(d.to_string());
        }
        t.join("\n")
    };

    view! {
        <div class="gp yt">
            <header class="gp-head">
                <h1>"Topics on YouTube"</h1>
                <span class="bf-k">"Which of these people would rather watch than read: YouTube interest next to Google, up to five topics"</span>
            </header>

            <ActionForm action=run attr:class="bf-card yt-form">
                <textarea name="topics" class="hidden-item" prop:value=topics></textarea>
                <div class="yt-tags">
                    {move || tags.get().into_iter().map(|t| {
                        let label = t.clone();
                        view! {
                            <span class="yt-tag">{label}
                                <button type="button" aria-label=format!("Remove {t}") on:click=move |_| tags.update(|v| v.retain(|x| x != &t))>"×"</button>
                            </span>
                        }
                    }).collect_view()}
                    <input type="text" class="yt-tags__in" autocomplete="off" aria-label="Add a topic"
                        placeholder={move || {
                            let n = tags.get().len();
                            if n == 0 { "Topics to compare, Enter after each" } else if n > 4 { "Five topics at most" } else { "Add a topic, Enter" }
                        }}
                        prop:value=move || draft.get()
                        on:input=move |e| {
                            let v = event_target_value(&e);
                            let has_comma = v.contains(',');
                            draft.set(v);
                            if has_comma { commit() }
                        }
                        on:keydown=move |e: leptos::ev::KeyboardEvent| {
                            if e.key() == "Enter" && !draft.get_untracked().trim().is_empty() {
                                e.prevent_default();
                                commit();
                            } else if e.key() == "Backspace" && draft.get_untracked().is_empty() {
                                tags.update(|t| { t.pop(); });
                            }
                        }/>
                </div>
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
                <button type="submit" class="bf-btn bf-btn--primary gp-go" disabled=move || run.pending().get() || topics().is_empty()>
                    {move || if run.pending().get() { "Asking Trends, ~30 s..." } else { "Compare" }}
                </button>
                <span class="bf-k">"about $0.10"</span>
                // Nobody publishes monthly YouTube searches; a figure from
                // elsewhere can scale the rest, and every estimate inherits
                // its error, so this stays folded away
                <details class="yt-scale">
                    <summary>"Scale to real numbers"</summary>
                    <p class="bf-p">"If you trust a monthly YouTube figure for one of the topics, enter it and the others scale to it. Leave empty for the ranking Trends actually measures."</p>
                    <div class="yt-scale__row">
                        <input type="text" name="anchor" class="bf-in" placeholder="one of the topics" autocomplete="off"/>
                        <input type="number" name="anchor_volume" class="bf-in" min="1" placeholder="its monthly YouTube searches"/>
                    </div>
                </details>
            </ActionForm>
            {move || run.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}

            <Transition fallback=|| ()>
                {move || history.get().and_then(|r| r.ok()).map(|list| {
                    if list.is_empty() {
                        return view! { <p class="bf-card bf-empty gp-empty">"No comparisons yet. Add two to five topics above."</p> }.into_any();
                    }
                    let gs = StoredValue::new(groups(list));
                    let current = move || {
                        let id = picked.get();
                        gs.with_value(|g| id.and_then(|id| g.iter().find(|x| x.run.id == id).cloned()).or_else(|| g.first().cloned()))
                    };
                    view! {
                        <div class="gp-md">
                            <nav class="bf-card gp-runs" aria-label="Comparisons">
                                <h3>"Comparisons"</h3>
                                {gs.with_value(|g| g.clone()).into_iter().map(|g| {
                                    let id = g.run.id.clone();
                                    let id2 = g.run.id.clone();
                                    let names = g.run.rows.iter().map(|r| r.keyword.clone()).collect::<Vec<_>>().join(" · ");
                                    let title = names.clone();
                                    let n = g.run.rows.len();
                                    let v = g.run.rows.iter().filter(|r| lean(r) == Lean::Video).count();
                                    let meta = format!("{n} topics · {} · {}", if v == 0 { "none for video".to_string() } else { format!("{v} for video") }, g.run.created_at);
                                    view! {
                                        <button type="button" class="gp-run yt-run"
                                            aria-current=move || (current().map(|c| c.run.id) == Some(id.clone())).then_some("true")
                                            on:click=move |_| picked.set(Some(id2.clone()))>
                                            <b title=title>{names}</b>
                                            <span>{meta}</span>
                                        </button>
                                    }
                                }).collect_view()}
                            </nav>
                            {move || current().map(|g| view! { <YoutubeDetail group=g/> })}
                        </div>
                    }.into_any()
                })}
            </Transition>
        </div>
    }
}

#[component]
fn YoutubeDetail(group: Group) -> impl IntoView {
    let c = group.run.clone();
    let scaled_note = group.scaled.as_ref().and_then(|s| match (&s.anchor, s.anchor_volume) {
        (Some(a), Some(v)) => Some(format!(" · scaled to {a} = {} YouTube searches / mo", format_volume(v))),
        _ => None,
    }).unwrap_or_default();
    let kicker = format!("{} · {}{}{}", c.country.to_uppercase(), c.created_at, scaled_note, if group.runs > 1 { format!(" · {} runs", group.runs) } else { String::new() });
    let sentence = verdict(&c.rows);
    // The first video topic named in the sentence is set in orange
    let first_video = c.rows.iter().find(|r| lean(r) == Lean::Video).map(|r| r.keyword.clone());
    let (lead, rest) = match &first_video {
        Some(k) if sentence.starts_with(k.as_str()) => (k.clone(), sentence[k.len()..].to_string()),
        _ => (String::new(), sentence.clone()),
    };
    let has_est = group.scaled.is_some();
    let g = group.clone();
    view! {
        <div class="gp-det">
            <section class="bf-card yt-verdict">
                <span class="bf-k">{kicker}</span>
                <p>{(!lead.is_empty()).then(|| view! { <em>{lead}</em> })}{rest}</p>
            </section>
            <section class="bf-card yt-fly">
                <div class="yt-legend"><span><i class="yt-sw yt-sw--y"></i>"YouTube interest"</span><span><i class="yt-sw yt-sw--g"></i>"Google interest"</span><span>"relative index, 100 = the loudest"</span></div>
                <div class="yt-r yt-r--h"><span>"Topic"</span><span class="yt-r__l">"YouTube"</span><span>"Google"</span><span class="yt-r__n">"Searches / mo"</span><span>"Lives"</span></div>
                {c.rows.iter().map(|r| {
                    let l = lean(r);
                    let est = estimate_for(&g, &r.keyword);
                    let main = match (est, r.google_volume) {
                        (Some(e), _) => format_volume(e),
                        (None, Some(v)) => format_volume(v),
                        (None, None) => "–".into(),
                    };
                    let sub = match (est, r.google_volume) {
                        (Some(_), Some(v)) => Some(format!("{} on Google", format_volume(v))),
                        (None, Some(_)) => Some("on Google".to_string()),
                        _ => None,
                    };
                    view! {
                        <div class="yt-r">
                            <span class="yt-r__t">{r.keyword.clone()}</span>
                            <span class="yt-bar yt-bar--y"><i style=format!("width:{:.1}%", r.youtube.clamp(0.0, 100.0))></i><span>{format!("{:.1}", r.youtube)}</span></span>
                            <span class="yt-bar yt-bar--g"><i style=format!("width:{:.1}%", r.web.clamp(0.0, 100.0))></i><span>{format!("{:.1}", r.web)}</span></span>
                            <span class="yt-r__n">{main}{sub.map(|s| view! { <small>{s}</small> })}</span>
                            <span class="yt-lean" data-k=l.key()>{l.label()}</span>
                        </div>
                    }
                }).collect_view()}
                {(!has_est).then(|| view! { <p class="bf-k yt-note">"Searches / mo is Google's; YouTube publishes none. Scale to real numbers above if you have one."</p> })}
            </section>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(k: &str, y: f64, w: f64) -> YoutubeCompareRow {
        YoutubeCompareRow { keyword: k.into(), youtube: y, web: w, google_volume: None, estimate: None }
    }

    #[test]
    fn one_video_topic_is_named_with_its_ratio() {
        let rows = vec![r("jak inwestować", 37.9, 5.5), r("obligacje", 31.3, 56.1), r("kredyt", 26.9, 81.9), r("lokata", 1.2, 46.6)];
        assert_eq!(verdict(&rows), "jak inwestować is a video topic: 7× more interest on YouTube than on Google. The other 3 are read, not watched.");
    }

    #[test]
    fn no_video_topic_says_so() {
        assert_eq!(verdict(&[r("a", 51.1, 82.4), r("b", 0.0, 24.8)]), "All read, not watched: none of these is a video topic.");
        assert_eq!(lean(&r("x", 0.0, 0.0)), Lean::Neither);
        assert_eq!(lean(&r("x", 45.5, 54.5)), Lean::Both);
    }

    #[test]
    fn the_same_set_folds_and_keeps_the_scaled_run() {
        let mk = |id: &str, est: Option<i64>| YoutubeCompare {
            id: id.into(),
            language: "pl".into(),
            country: "pl".into(),
            rows: vec![YoutubeCompareRow { keyword: "lokata".into(), youtube: 1.2, web: 46.6, google_volume: None, estimate: est }, r("kredyt", 27.0, 82.8)],
            anchor: None,
            anchor_volume: None,
            created_at: String::new(),
        };
        let gs = groups(vec![mk("new", None), mk("old", Some(241))]);
        assert_eq!(gs.len(), 1);
        assert_eq!(gs[0].run.id, "new");
        assert_eq!(gs[0].runs, 2);
        assert_eq!(estimate_for(&gs[0], "lokata"), Some(241));
    }
}
