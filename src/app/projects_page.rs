//! All projects as cards. The whole card opens its project; the open one is
//! outlined in orange. A last card makes a new project. No colour other than
//! the accent, no button repeated on every card.

use super::*;

#[component]
pub(super) fn ProjectsPage() -> impl IntoView {
    let create = ServerAction::<CreateProject>::new();
    let open = ServerAction::<SwitchProject>::new();
    let cards = Resource::new(|| (), |_| project_cards());
    view! {
        <crate::landing::AsciiBackdrop/>
        <div class="pj">
            <header class="pj-top">
                <a class="pj-brand" href="/">"monoask"<i class="wm-dot">"."</i></a>
                <nav class="pj-nav">
                    <a href="/">"Home page"</a>
                    <ThemeToggle/>
                    <SignOutLink/>
                </nav>
            </header>
            <div class="gp-head pj-head">
                <h1>"Your projects"</h1>
                <span class="bf-k">"Each project keeps its own searches, briefs, drafts, site and API tokens."</span>
            </div>
            {move || open.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}
            <Suspense fallback=|| view! { <p class="bf-k">"Loading…"</p> }>
                {move || cards.get().map(|r| match r {
                    Err(e) => view! { <p class="error">{e.to_string()}</p> }.into_any(),
                    Ok(ps) => {
                        let none = ps.is_empty();
                        view! {
                            <ul class="pj-grid">
                                {ps.into_iter().map(|p| {
                                    let id = p.id.clone();
                                    let active = match p.last_activity.clone() {
                                        Some(a) => format!("Last active {a}"),
                                        None => "Nothing yet".to_string(),
                                    };
                                    let role = {
                                        let mut c = p.role.chars();
                                        c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
                                    };
                                    view! {
                                        <li>
                                            <ActionForm action=open attr:class="pj-form">
                                                <input type="hidden" name="id" value=id/>
                                                <button type="submit" class="pj-card" data-on=p.current.then_some("")
                                                    aria-label=format!("Open {}", p.name) disabled=move || open.pending().get()>
                                                    <span class="pj-card__top">
                                                        <b>{p.name.clone()}</b>
                                                        {if p.current {
                                                            view! { <span class="pj-now">"Open now"</span> }.into_any()
                                                        } else {
                                                            view! { <span class="pj-go">"Open ›"</span> }.into_any()
                                                        }}
                                                    </span>
                                                    <span class="pj-site" data-none=p.domain.is_none().then_some("")>
                                                        {p.domain.clone().unwrap_or_else(|| "No site set".into())}
                                                    </span>
                                                    <span class="pj-nums">
                                                        <span><b>{format_volume(p.searches)}</b>{if p.searches == 1 { "search" } else { "searches" }}</span>
                                                        <span><b>{format_volume(p.briefs)}</b>{if p.briefs == 1 { "brief" } else { "briefs" }}</span>
                                                        <span><b>{format_volume(p.drafts)}</b>{if p.drafts == 1 { "draft" } else { "drafts" }}</span>
                                                    </span>
                                                    <span class="bf-k">{format!("{active} · {role}")}</span>
                                                </button>
                                            </ActionForm>
                                        </li>
                                    }
                                }).collect_view()}
                                <li>
                                    <ActionForm action=create attr:class="pj-new">
                                        <b>{if none { "Your first project" } else { "New project" }}</b>
                                        <input type="text" name="name" class="bf-in" placeholder="Project name, e.g. client" required maxlength="80" aria-label="Project name"/>
                                        <input type="text" name="domain" class="bf-in" placeholder="Site, e.g. kawa.pl (optional)" autocomplete="off" aria-label="Site domain (optional)"/>
                                        <button type="submit" class="bf-btn bf-btn--primary" disabled=move || create.pending().get()>
                                            {move || if create.pending().get() { "Creating…" } else { "Create and open" }}
                                        </button>
                                        {move || create.value().get().and_then(|r| r.err()).map(|e| view! { <p class="error">{e.to_string()}</p> })}
                                    </ActionForm>
                                </li>
                            </ul>
                        }.into_any()
                    }
                })}
            </Suspense>
        </div>
    }
}
