//! Settings of the open project, as one column of sections: each setting a
//! row with a sentence on what it is for, the field on the right. The site
//! and the default market live here too, not only in the sidebar and the
//! browser. Tokens are a table; a new one is shown once with a Copy button.

use super::*;
use crate::domain::MARKETS;

/// "Nov 12" from an RFC3339 time; the value itself when unfamiliar
pub(super) fn short_day(value: &str) -> String {
    const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    (|| {
        if value.get(4..5)? != "-" || value.get(7..8)? != "-" {
            return None;
        }
        let month = value.get(5..7)?.parse::<usize>().ok()?;
        let day = value.get(8..10)?.parse::<u8>().ok()?;
        Some(format!("{} {day}", MONTHS.get(month.checked_sub(1)?)?))
    })()
    .unwrap_or_else(|| value.to_string())
}

#[component]
pub(super) fn SettingsPage() -> impl IntoView {
    let rename = ServerAction::<RenameProject>::new();
    let set_site = ServerAction::<SetMyDomain>::new();
    let mint = ServerAction::<CreateToken>::new();
    let revoke = ServerAction::<RevokeToken>::new();
    let projects = Resource::new(move || rename.version().get(), |_| list_projects());
    let site_now = Resource::new(move || set_site.version().get(), |_| my_domain());
    let tokens = Resource::new(move || (mint.version().get(), revoke.version().get()), |_| list_tokens());

    // What is stored, and what is in the fields
    let stored_name = RwSignal::new(String::new());
    let stored_site = RwSignal::new(String::new());
    let stored_market = RwSignal::new("pl-pl".to_string());
    let role = RwSignal::new(String::new());
    let name = RwSignal::new(String::new());
    let site = RwSignal::new(String::new());
    let market = RwSignal::new("pl-pl".to_string());
    let saved = RwSignal::new(false);
    let copied = RwSignal::new(false);

    Effect::new(move |_| {
        if let Some(Ok(ps)) = projects.get() {
            if let Some(p) = ps.into_iter().find(|p| p.current) {
                stored_name.set(p.name.clone());
                name.set(p.name);
                role.set(p.role);
            }
        }
    });
    Effect::new(move |_| {
        if let Some(Ok(d)) = site_now.get() {
            stored_site.set(d.clone());
            site.set(d);
        }
    });
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        if let Some(m) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item("atp.market").ok().flatten()) {
            stored_market.set(m.clone());
            market.set(m);
        }
    });
    Effect::new(move |_| {
        if mint.version().get() > 0 {
            copied.set(false);
        }
    });

    let dirty = move || name.get() != stored_name.get() || site.get() != stored_site.get() || market.get() != stored_market.get();
    let busy = move || rename.pending().get() || set_site.pending().get();
    let owner = move || role.get() == "owner";
    let error = move || {
        rename.value().get().and_then(|r| r.err()).or_else(|| set_site.value().get().and_then(|r| r.err())).map(|e| e.to_string())
    };
    let save = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let n = name.get_untracked();
        if n.trim() != stored_name.get_untracked() && !n.trim().is_empty() {
            rename.dispatch(RenameProject { name: n.trim().to_string() });
        }
        let s = site.get_untracked();
        if s.trim() != stored_site.get_untracked() {
            set_site.dispatch(SetMyDomain { domain: s.trim().to_string() });
        }
        let m = market.get_untracked();
        #[cfg(feature = "hydrate")]
        if let Some(st) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = st.set_item("atp.market", &m);
        }
        stored_market.set(m);
        saved.set(true);
    };

    view! {
        <div class="gp st">
            <header class="gp-head">
                <h1>"Settings"</h1>
                <span class="bf-k">
                    {move || {
                        let n = stored_name.get();
                        if n.is_empty() { "For the project open now.".to_string() } else { format!("For the project open now, {n}. ") }
                    }}
                    <a href="/projects">"Switch or create projects"</a>
                </span>
            </header>

            <form class="bf-card st-sec" on:submit=save>
                <h2>"Project"</h2>
                <label class="st-row">
                    <span class="st-l"><b>"Name"</b><span>"Shown in the project switcher and the breadcrumbs."</span></span>
                    <input class="bf-in st-in" type="text" required maxlength="80" disabled=move || !owner()
                        prop:value=move || name.get() on:input=move |e| { saved.set(false); name.set(event_target_value(&e)) }/>
                </label>
                <label class="st-row">
                    <span class="st-l"><b>"Your site"</b><span>"Used to find your pages in results, AI answers, Radar and the keyword gap. Leave empty to clear."</span></span>
                    <input class="bf-in st-in" type="text" placeholder="e.g. kawa.pl" autocomplete="off"
                        prop:value=move || site.get() on:input=move |e| { saved.set(false); site.set(event_target_value(&e)) }/>
                </label>
                <label class="st-row">
                    <span class="st-l"><b>"Default market"</b><span>"Picked first in research, the gap, YouTube and Pages. Kept in this browser."</span></span>
                    <select class="rs-market st-in" prop:value=move || market.get() on:change=move |e| { saved.set(false); market.set(event_target_value(&e)) }>
                        {MARKETS.iter().map(|m| view! {
                            <option value=format!("{}-{}", m.language, m.country)>{m.label}</option>
                        }).collect_view()}
                    </select>
                </label>
                <div class="st-row">
                    <span class="st-l"><b>"Your role"</b><span>"Owners can rename the project and manage its tokens."</span></span>
                    <span class="st-tag">{move || {
                        let r = role.get();
                        let mut c = r.chars();
                        c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_else(|| "–".into())
                    }}</span>
                </div>
                <div class="st-foot">
                    {move || error().map(|e| view! { <span class="error st-err">{e}</span> })}
                    <span class="bf-k">{move || if busy() { "Saving…" } else if dirty() { "Unsaved changes" } else if saved.get() && error().is_none() { "Saved" } else { "" }}</span>
                    <button type="submit" class="bf-btn bf-btn--primary" disabled=move || !dirty() || busy()>"Save"</button>
                </div>
            </form>

            <section class="bf-card st-sec">
                <h2>"API tokens"
                    <span class="bf-k">"Send as "<code>"Authorization: Bearer atp_…"</code>" · works only in this project · "<a href="/v1/openapi.yaml">"API reference"</a></span>
                </h2>
                <ActionForm action=mint attr:class="st-mint">
                    <input type="text" name="name" class="bf-in st-in" placeholder="Token name, e.g. marketing app" required aria-label="Token name" autocomplete="off"/>
                    <button type="submit" class="bf-btn" disabled=move || mint.pending().get() || !owner()>"Create token"</button>
                </ActionForm>
                {move || mint.value().get().map(|r| match r {
                    Ok(t) => {
                        let secret = t.secret.clone();
                        view! {
                            <div class="st-secret">
                                <b>"Copy it now, it is shown once:"</b>
                                <code>{t.secret}</code>
                                <button type="button" class="bf-btn st-sm" on:click=move |_| {
                                    #[cfg(feature = "hydrate")]
                                    if let Some(w) = web_sys::window() {
                                        let _ = w.navigator().clipboard().write_text(&secret);
                                    }
                                    #[cfg(not(feature = "hydrate"))]
                                    let _ = &secret;
                                    copied.set(true);
                                }>{move || if copied.get() { "Copied" } else { "Copy" }}</button>
                            </div>
                        }.into_any()
                    }
                    Err(e) => view! { <p class="error st-pad">{e.to_string()}</p> }.into_any(),
                })}
                {move || revoke.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error st-pad">{e.to_string()}</p> })}
                <Suspense fallback=|| ()>
                    {move || tokens.get().map(|r| match r {
                        Err(e) => view! { <p class="bf-k st-pad">{e.to_string()}</p> }.into_any(),
                        Ok(ts) if ts.is_empty() => view! { <p class="bf-k st-pad">"No tokens yet."</p> }.into_any(),
                        Ok(ts) => view! {
                            <div class="st-tr st-tr--h"><span>"Name"</span><span>"Token"</span><span>"Created"</span><span>"Last used"</span><span></span></div>
                            {ts.into_iter().map(|t| {
                                let id = t.id.clone();
                                view! {
                                    <div class="st-tr" data-off=t.revoked.then_some("")>
                                        <b>{t.name.clone()}</b>
                                        <code>{format!("{}…", t.prefix)}</code>
                                        <span class="st-dim">{short_day(&t.created_at)}</span>
                                        <span class="st-dim">{t.last_used_at.as_deref().map(short_day).unwrap_or_else(|| "never".into())}</span>
                                        {if t.revoked {
                                            view! { <span class="st-dim st-end">"Revoked"</span> }.into_any()
                                        } else {
                                            view! {
                                                <ActionForm action=revoke attr:class="st-end">
                                                    <input type="hidden" name="id" value=id/>
                                                    <button type="submit" class="bf-btn st-sm st-ghost" disabled=move || !owner()
                                                        title="Stops the token working at once; it cannot be undone">"Revoke"</button>
                                                </ActionForm>
                                            }.into_any()
                                        }}
                                    </div>
                                }
                            }).collect_view()}
                        }.into_any(),
                    })}
                </Suspense>
            </section>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_are_short_and_unknown_values_kept() {
        assert_eq!(short_day("2026-11-12T08:01:02.123+00:00"), "Nov 12");
        assert_eq!(short_day("yesterday"), "yesterday");
    }
}
