//! Breadcrumbs over every workspace page: project › section › item. The
//! section comes from the address; a detail page (a search result, a brief)
//! names itself with `name_page`, which clears again when the page goes.
//! They replace the per-page "← Back" links, so the way up is always in the
//! same place.

use super::*;

/// The current page's own name, for the last crumb
#[derive(Clone, Copy)]
pub(super) struct PageName(pub RwSignal<Option<String>>);

/// Names the current page in the breadcrumbs, until the page is left
pub(super) fn name_page(name: String) {
    if let Some(PageName(sig)) = use_context::<PageName>() {
        // After hydration, so the server's and the browser's first render match
        Effect::new(move |_| sig.set(Some(name.clone())));
        on_cleanup(move || {
            sig.try_set(None);
        });
    }
}

/// The section a path belongs to: its label, where it lives, and whether
/// the path is a page inside it rather than the section itself
fn section(path: &str) -> Option<(&'static str, &'static str, bool)> {
    let s = |label, href, inner| Some((label, href, inner));
    match path {
        "/research" => s("Research", "/research", false),
        p if p.starts_with("/search/") => s("Research", "/research", true),
        "/briefs" => s("Content briefs", "/briefs", false),
        "/articles" => s("Articles", "/articles", false),
        "/people" => s("People", "/people", false),
        "/calendar" => s("Calendar", "/calendar", false),
        "/connectors" => s("Connectors", "/connectors", false),
        p if p.starts_with("/brief/") => s("Content briefs", "/briefs", true),
        "/gap" => s("Keyword gap", "/gap", false),
        "/youtube" => s("YouTube", "/youtube", false),
        "/pages" => s("Pages", "/pages", false),
        "/radar" => s("Radar", "/radar", false),
        "/settings" => s("Settings", "/settings", false),
        _ => None,
    }
}

#[component]
pub(super) fn Breadcrumbs() -> impl IntoView {
    let location = use_location();
    let PageName(name) = expect_context::<PageName>();
    let projects = Resource::new(|| (), |_| list_projects());
    let chevron = || view! {
        <svg class="crumbs__sep" viewBox="0 0 16 16" width="12" height="12" aria-hidden="true"><path d="M6 3.5 10.5 8 6 12.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"/></svg>
    };

    view! {
        <nav class="crumbs" aria-label="Breadcrumb">
            <ol>
                <li>
                    <a href="/projects">
                        <Suspense fallback=|| "Project">
                            {move || projects.get().and_then(|r| r.ok()).map(|ps| {
                                ps.into_iter().find(|p| p.current).map(|p| p.name).unwrap_or_else(|| "Project".into())
                            })}
                        </Suspense>
                    </a>
                </li>
                {move || {
                    let path = location.pathname.get();
                    section(&path).map(|(label, href, inner)| {
                        let item = name.get();
                        // The section is the current page unless a page inside it is open
                        let last_is_section = !inner || item.is_none();
                        view! {
                            <li>
                                {chevron()}
                                {if last_is_section && !inner {
                                    view! { <span aria-current="page">{label}</span> }.into_any()
                                } else {
                                    view! { <a href=href>{label}</a> }.into_any()
                                }}
                            </li>
                            {(inner).then(|| view! {
                                <li class="crumbs__item">
                                    {chevron()}
                                    <span aria-current="page" title=item.clone().unwrap_or_default()>
                                        {item.clone().unwrap_or_else(|| "…".into())}
                                    </span>
                                </li>
                            })}
                        }
                    })
                }}
            </ol>
        </nav>
    }
}
