//! Articles: every piece of writing from idea to published, as one list.
//!
//! An article is a topic with a brief behind it. It carries what the brief
//! does not: a status the team moves along, who has it, when it goes out and,
//! once live, its address, which is handed to Pages so its Google position
//! and AI citations are checked from then on. Shown as a table to filter or
//! as a board to move cards between statuses.

use super::*;
use serde::{Deserialize, Serialize};

/// The statuses in order, with their labels.
pub(super) const STATUSES: [(&str, &str); 5] = [
    ("idea", "Idea"),
    ("draft", "Draft"),
    ("review", "To review"),
    ("scheduled", "Scheduled"),
    ("published", "Published"),
];

fn status_label(s: &str) -> &'static str {
    STATUSES.iter().find(|(k, _)| *k == s).map(|(_, l)| *l).unwrap_or("Idea")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ArticleItem {
    pub id: String,
    pub title: String,
    pub topic: String,
    pub status: String,
    pub author: Option<String>,
    /// YYYY-MM-DD
    pub publish_at: Option<String>,
    pub url: Option<String>,
    pub brief_id: Option<String>,
    pub search_keyword: Option<String>,
    /// Best Google position at the last check, once live
    pub rank: Option<i32>,
    /// Whether Perplexity cited the page at the last check
    pub cited: Option<bool>,
    pub updated: String,
    /// The month the topic's searches peak, when it has a clear season
    #[serde(default)]
    pub peak: Option<String>,
    /// YYYY-MM-DD: seven weeks before the next peak, time for Google to rank it
    #[serde(default)]
    pub suggest: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ArticlesOverview {
    pub items: Vec<ArticleItem>,
    pub can_write: bool,
    /// YYYY-MM-DD on the server, so the calendar opens on this month
    #[serde(default)]
    pub today: String,
}

/// Every article of the project. Briefs without an article get one here,
/// one per topic, so the list is complete without anyone creating them by
/// hand; an article still at idea or draft follows its brief's drafts.
#[server(ListArticles, "/api")]
pub async fn list_articles() -> Result<ArticlesOverview, ServerFnError> {
    let st = ssr::state()?;
    let c = ssr::ctx()?;
    let project = c.project_id;
    let guest = c.is_guest();
    let can_write = ssr::writer().is_ok();
    let err = |e: sqlx::Error| ServerFnError::new(e.to_string());

    if can_write {
        // one article per topic, from its newest brief
        sqlx::query(
            "insert into articles (project_id, brief_id, title, topic)
             select distinct on (lower(trim(b.topic))) b.project_id, b.id, b.topic, b.topic
               from briefs b
              where b.project_id = $1
                and not exists (select 1 from articles a
                                 where a.project_id = b.project_id
                                   and lower(trim(a.topic)) = lower(trim(b.topic)))
              order by lower(trim(b.topic)), b.created_at desc
             on conflict (brief_id) do nothing",
        )
        .bind(project)
        .execute(&st.pool)
        .await
        .map_err(err)?;
        // a written draft moves an idea to draft, and names the article
        sqlx::query(
            "update articles a
                set status = case when a.status = 'idea' then 'draft' else a.status end,
                    title = coalesce(nullif(trim(substring(d.content from '^#\\s+([^\\n]+)')), ''), a.title),
                    updated_at = now()
               from (select distinct on (dr.brief_id) dr.brief_id, dr.content
                       from drafts dr
                      where dr.status = 'done' and dr.kind = 'article' and dr.content is not null
                      order by dr.brief_id, dr.created_at desc) d
              where d.brief_id = a.brief_id and a.project_id = $1
                and a.status in ('idea', 'draft')
                and (a.status = 'idea'
                     or (a.title = a.topic
                         and coalesce(nullif(trim(substring(d.content from '^#\\s+([^\\n]+)')), ''), a.title) <> a.title))",
        )
        .bind(project)
        .execute(&st.pool)
        .await
        .map_err(err)?;
    }

    type Row = (
        uuid::Uuid,
        String,
        String,
        String,
        Option<String>,
        Option<chrono::NaiveDate>,
        Option<String>,
        Option<uuid::Uuid>,
        Option<String>,
        Option<i32>,
        Option<bool>,
        chrono::DateTime<chrono::Utc>,
    );
    let rows: Vec<Row> = sqlx::query_as(
        "select a.id, a.title, a.topic, a.status, a.author, a.publish_at, a.url, a.brief_id,
                s.keyword, c.best_rank, c.cited, a.updated_at
           from articles a
           left join briefs b on b.id = a.brief_id
           left join searches s on s.id = b.search_id
           left join tracked_pages t on t.project_id = a.project_id and t.url = a.url
           left join lateral (select best_rank, cited from page_checks pc
                               where pc.page_id = t.id order by checked_at desc limit 1) c on true
          where a.project_id = $1
            and (not $2 or exists (select 1 from article_shares sh join users u on lower(u.email) = lower(sh.email)
                                    where sh.article_id = a.id and u.id = $3))
          order by case a.status when 'review' then 0 when 'draft' then 1 when 'scheduled' then 2
                                 when 'idea' then 3 else 4 end,
                   a.publish_at nulls last, a.updated_at desc",
    )
    .bind(project)
    .bind(guest)
    .bind(c.user_id)
    .fetch_all(&st.pool)
    .await
    .map_err(err)?;

    // the season: twelve months of the topic's own phrase, from its research
    let seasons: Vec<(uuid::Uuid, String, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "select distinct on (a.id) a.id, sg.monthly::text, s.created_at
           from articles a
           join briefs b on b.id = a.brief_id
           join searches s on s.id = b.search_id
           join suggestions sg on sg.search_id = s.id and lower(trim(sg.text)) = lower(trim(a.topic))
          where a.project_id = $1 and sg.monthly is not null
          order by a.id, s.created_at desc",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(err)?;
    let today = chrono::Utc::now().date_naive();
    let season = |id: &uuid::Uuid| -> (Option<String>, Option<String>) {
        let Some((_, m, at)) = seasons.iter().find(|x| &x.0 == id) else { return (None, None) };
        season_of(&serde_json::from_str::<Vec<i64>>(m).unwrap_or_default(), at.date_naive(), today)
    };

    Ok(ArticlesOverview {
        items: rows
            .into_iter()
            .map(|r| ArticleItem {
                id: r.0.to_string(),
                title: r.1,
                topic: r.2,
                status: r.3,
                author: r.4,
                publish_at: r.5.map(|d| d.format("%Y-%m-%d").to_string()),
                url: r.6,
                brief_id: r.7.map(|u| u.to_string()),
                search_keyword: r.8,
                rank: r.9,
                cited: r.10,
                updated: ssr::humanise_age(r.11),
                peak: season(&r.0).0,
                suggest: season(&r.0).1,
            })
            .collect(),
        can_write,
        today: today.format("%Y-%m-%d").to_string(),
    })
}

/// The month a topic peaks in and the day to publish for it: seven weeks
/// ahead of the next peak. None when the twelve months show no clear season
/// (a peak under a quarter above the median is weather, not a season).
#[cfg(feature = "ssr")]
fn season_of(monthly: &[i64], measured: chrono::NaiveDate, today: chrono::NaiveDate) -> (Option<String>, Option<String>) {
    use chrono::{Datelike, Months, NaiveDate};
    if monthly.len() != 12 {
        return (None, None);
    }
    let mut sorted = monthly.to_vec();
    sorted.sort();
    let median = sorted[6].max(1);
    let Some((i, &top)) = monthly.iter().enumerate().max_by_key(|(_, v)| **v) else { return (None, None) };
    if top * 4 < median * 5 {
        return (None, None);
    }
    // the last value is the month before the research ran
    let Some(first) = NaiveDate::from_ymd_opt(measured.year(), measured.month(), 1) else { return (None, None) };
    let Some(peak) = first.checked_sub_months(Months::new((12 - i) as u32)) else { return (None, None) };
    // the next peak at least two weeks away; closer than seven weeks means
    // publish as soon as possible rather than wait a year
    let mut next = peak;
    while next < today + chrono::Duration::days(14) {
        match next.checked_add_months(Months::new(12)) { Some(n) => next = n, None => return (None, None) }
    }
    let best = (next - chrono::Duration::days(49)).max(today);
    (Some(next.format("%B").to_string()), Some(best.format("%Y-%m-%d").to_string()))
}

/// Changes an article's status, owner or date. Empty strings clear a field.
#[server(UpdateArticle, "/api")]
pub async fn update_article(
    id: String,
    status: Option<String>,
    author: Option<String>,
    publish_at: Option<String>,
) -> Result<(), ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    // a reviewer moves articles through review, and changes nothing else
    let c = ssr::ctx()?;
    let reviewing = c.role == "reviewer" && author.is_none() && publish_at.is_none();
    let project = if reviewing { c.project_id } else { ssr::writer()? };
    if let Some(s) = status.as_deref() {
        if !STATUSES.iter().any(|(k, _)| *k == s) || s == "published" {
            return Err(ServerFnError::new("unknown status; publishing goes through Mark as published"));
        }
    }
    let date = match publish_at.as_deref().map(str::trim) {
        Some("") => Some(None),
        Some(d) => Some(Some(
            chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").map_err(|_| ServerFnError::new("the date should read like 2026-11-26"))?,
        )),
        None => None,
    };
    sqlx::query(
        "update articles set
            status = coalesce($3, status),
            author = case when $4 then nullif(trim($5), '') else author end,
            publish_at = case when $6 then $7 else publish_at end,
            updated_at = now()
          where id = $1 and project_id = $2",
    )
    .bind(uid)
    .bind(project)
    .bind(status)
    .bind(author.is_some())
    .bind(author.unwrap_or_default())
    .bind(date.is_some())
    .bind(date.flatten())
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

/// Marks an article live at `url` and hands the address to Pages, which
/// checks its Google position and AI citations every week from then on.
#[server(MarkPublished, "/api")]
pub async fn mark_published(id: String, url: String) -> Result<(), ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    let project = ssr::writer()?;
    let url = url.trim().to_string();
    if url.is_empty() || !url.contains('.') {
        return Err(ServerFnError::new("enter the address the article is live at"));
    }
    let url = if url.starts_with("http") { url } else { format!("https://{url}") };
    let head: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "select a.topic, b.language, b.country
           from articles a left join briefs b on b.id = a.brief_id
          where a.id = $1 and a.project_id = $2",
    )
    .bind(uid)
    .bind(project)
    .fetch_optional(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    let Some((topic, language, country)) = head else {
        return Err(ServerFnError::new("article not found"));
    };
    let market = match (language, country) {
        (Some(l), Some(c)) => format!("{l}-{c}"),
        _ => String::new(),
    };
    // Pages first: if the address cannot be tracked, the article stays as it was
    track_page(url.clone(), topic, market, String::new()).await?;
    sqlx::query(
        "update articles set status = 'published', url = $3, published_at = now(),
                publish_at = coalesce(publish_at, current_date), updated_at = now()
          where id = $1 and project_id = $2",
    )
    .bind(uid)
    .bind(project)
    .bind(&url)
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Share {
    pub email: String,
    pub name: Option<String>,
    pub access: String,
    /// Their project role, when they have one
    pub role: Option<String>,
}

/// Who an article is open to: the people it is shared with by email.
#[server(ArticleShares, "/api")]
pub async fn article_shares(id: String) -> Result<Vec<Share>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    let project = ssr::project()?;
    let rows: Vec<(String, Option<String>, String, Option<String>)> = sqlx::query_as(
        "select s.email, u.name, s.access,
                coalesce(m.role, (select i.role from project_invites i where i.project_id = a.project_id and lower(i.email) = lower(s.email)))
           from article_shares s
           join articles a on a.id = s.article_id
           left join users u on lower(u.email) = lower(s.email)
           left join project_members m on m.project_id = a.project_id and m.user_id = u.id
          where s.article_id = $1 and a.project_id = $2
          order by s.created_at",
    )
    .bind(uid)
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows.into_iter().map(|r| Share { email: r.0, name: r.1, access: r.2, role: r.3 }).collect())
}

/// Opens an article to one person by email. Someone outside the project
/// becomes a guest of it, who sees this article and nothing else.
#[server(ShareArticle, "/api")]
pub async fn share_article(id: String, email: String, access: String) -> Result<(), ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    let project = ssr::writer()?;
    let me = ssr::ctx()?.user_id;
    let email = email.trim().to_lowercase();
    if email.len() < 5 || !email.contains('@') || !email.contains('.') || email.contains(' ') {
        return Err(ServerFnError::new("that does not look like an email address"));
    }
    if !["edit", "comment", "view"].contains(&access.as_str()) {
        return Err(ServerFnError::new("unknown access"));
    }
    let ours: bool = sqlx::query_scalar("select exists(select 1 from articles where id = $1 and project_id = $2)")
        .bind(uid)
        .bind(project)
        .fetch_one(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    if !ours {
        return Err(ServerFnError::new("not found"));
    }
    super::people_page::grant(&st.pool, project, me, &email, "guest", true).await?;
    sqlx::query(
        "insert into article_shares (article_id, email, access, invited_by) values ($1, $2, $3, $4)
         on conflict (article_id, email) do update set access = excluded.access",
    )
    .bind(uid)
    .bind(&email)
    .bind(&access)
    .bind(me)
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

#[server(UnshareArticle, "/api")]
pub async fn unshare_article(id: String, email: String) -> Result<(), ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    let project = ssr::writer()?;
    sqlx::query(
        "delete from article_shares s using articles a
          where a.id = s.article_id and s.article_id = $1 and a.project_id = $2 and lower(s.email) = lower($3)",
    )
    .bind(uid)
    .bind(project)
    .bind(&email)
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

/// The share card for one article: who has it and how, and a field to add someone.
#[component]
fn ShareCard(id: String, title: String, on_close: Callback<()>) -> impl IntoView {
    let id = StoredValue::new(id);
    let tick = RwSignal::new(0u32);
    let list = Resource::new(move || tick.get(), move |_| article_shares(id.get_value()));
    let email = RwSignal::new(String::new());
    let access = RwSignal::new("edit".to_string());
    let err = RwSignal::new(None::<String>);
    let busy = RwSignal::new(false);
    let act = move |f: std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), ServerFnError>>>>| {
        busy.set(true);
        leptos::task::spawn_local(async move {
            match f.await { Ok(()) => { err.set(None); tick.update(|t| *t += 1); } Err(e) => err.set(Some(plain_error(&e))) }
            busy.set(false);
        });
    };
    const ACCESS: [(&str, &str); 3] = [("edit", "Can edit"), ("comment", "Can comment"), ("view", "Can view")];
    view! {
        <div class="sh-ov" on:click=move |_| on_close.run(())>
            <div class="sh" role="dialog" aria-label="Share" on:click=|e| e.stop_propagation()>
                <h3>{format!("Share “{title}”")}</h3>
                <p class="bf-k">"Someone outside the project becomes its guest and sees only this article. Project members keep their own role."</p>
                <div class="sh-add">
                    <input type="email" class="pt-filter" placeholder="Email, e.g. copywriter@agency.pl" prop:value=move || email.get() on:input=move |e| email.set(event_target_value(&e))/>
                    <select class="pt-kind" prop:value=move || access.get() on:change=move |e| access.set(event_target_value(&e))>
                        {ACCESS.iter().map(|(k, l)| view! { <option value=*k>{*l}</option> }).collect_view()}
                    </select>
                    <button type="button" class="bf-btn bf-btn--primary" disabled=move || busy.get() || email.get().trim().is_empty()
                        on:click=move |_| { let (e, a) = (email.get_untracked(), access.get_untracked()); email.set(String::new()); act(Box::pin(share_article(id.get_value(), e, a))); }>"Invite"</button>
                </div>
                {move || err.get().map(|e| view! { <p class="error">{e}</p> })}
                <ul class="sh-list">
                    <Suspense fallback=|| ()>
                        {move || list.get().map(|r| match r {
                            Err(e) => view! { <li class="error">{plain_error(&e)}</li> }.into_any(),
                            Ok(v) if v.is_empty() => view! { <li class="bf-k">"Not shared with anyone yet. Project members see it through their role."</li> }.into_any(),
                            Ok(v) => v.into_iter().map(|s| {
                                let (e1, e2) = (s.email.clone(), s.email.clone());
                                let who = s.name.clone().unwrap_or_else(|| s.email.clone());
                                let sub = match (s.name.is_some(), s.role.as_deref()) {
                                    (_, Some("guest")) | (_, None) => format!("{} · guest, this article only", s.email),
                                    (_, Some(r)) => format!("{} · {} of the project", s.email, super::people_page::role_label(r)),
                                };
                                view! {
                                    <li>
                                        <span class="pp-av" data-r=s.role.clone().unwrap_or_else(|| "guest".into())>{who.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default()}</span>
                                        <span class="sh-who"><b>{who}</b><small>{sub}</small></span>
                                        <select class="pp-role" aria-label="Access" on:change=move |e| act(Box::pin(share_article(id.get_value(), e1.clone(), event_target_value(&e))))>
                                            {ACCESS.iter().map(|(k, l)| view! { <option value=*k selected=*k == s.access>{*l}</option> }).collect_view()}
                                        </select>
                                        <button type="button" class="sh-x" title="Remove access" on:click=move |_| act(Box::pin(unshare_article(id.get_value(), e2.clone())))>"×"</button>
                                    </li>
                                }
                            }).collect_view().into_any(),
                        })}
                    </Suspense>
                </ul>
                <div class="sh-foot"><button type="button" class="bf-btn" on:click=move |_| on_close.run(())>"Done"</button></div>
            </div>
        </div>
    }
}

/// "Laptop bez systemu: czy warto?" as "laptop-bez-systemu-czy-warto"
fn slugify(t: &str) -> String {
    let map = |c: char| match c {
        'ą' => 'a', 'ć' => 'c', 'ę' => 'e', 'ł' => 'l', 'ń' => 'n', 'ó' => 'o', 'ś' => 's', 'ź' | 'ż' => 'z',
        'ä' => 'a', 'ö' => 'o', 'ü' => 'u', 'é' | 'è' => 'e', 'á' | 'à' => 'a', 'í' => 'i', 'ú' => 'u',
        c => c,
    };
    let s: String = t.to_lowercase().chars().map(map).map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    s.split('-').filter(|w| !w.is_empty()).take(10).collect::<Vec<_>>().join("-")
}

/// Sends an article out: through a connected CMS or webhook, or by hand
/// with the address it is already live at.
#[component]
fn PublishCard(id: String, title: String, date: Option<String>, on_close: Callback<bool>) -> impl IntoView {
    let conns = Resource::new(|| (), |_| super::connectors_page::list_connectors());
    let via = RwSignal::new(String::new());
    let mode = RwSignal::new("draft".to_string());
    let slug = RwSignal::new(slugify(&title));
    let url = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let msg = RwSignal::new(None::<Result<String, String>>);
    let id = StoredValue::new(id);
    let has_date = date.is_some();
    let date_l = date.clone().unwrap_or_default();
    let go = move |_| {
        busy.set(true);
        msg.set(None);
        let (v, m, sl, u) = (via.get_untracked(), mode.get_untracked(), slug.get_untracked(), url.get_untracked());
        leptos::task::spawn_local(async move {
            let r = if v == "manual" {
                mark_published(id.get_value(), u).await.map(|_| "Marked as published. Pages will check it every week.".to_string())
            } else {
                super::connectors_page::publish_article(id.get_value(), v, m, sl).await
            };
            msg.set(Some(r.map_err(|e| plain_error(&e))));
            busy.set(false);
        });
    };
    view! {
        <div class="sh-ov" on:click=move |_| on_close.run(false)>
            <div class="sh pb" role="dialog" aria-label="Publish" on:click=|e| e.stop_propagation()>
                <h3>{format!("Publish “{title}”")}</h3>
                <p class="bf-k">"Sends the newest finished draft. A live address goes to Pages, which checks its Google position and AI citations every week."</p>
                <Suspense fallback=|| view! { <p class="bf-k">"Loading connectors…"</p> }>
                    {move || conns.get().map(|r| {
                        let list = r.map(|c| c.list).unwrap_or_default();
                        if via.get_untracked().is_empty() {
                            via.set(list.first().map(|c| c.kind.clone()).unwrap_or_else(|| "manual".into()));
                        }
                        let opts: Vec<(String, String, String)> = list.iter().map(|c| (c.kind.clone(),
                            if c.kind == "wordpress" { "WordPress".to_string() } else { "Webhook".to_string() },
                            crate::aeo::normalise_domain(&c.address))).collect();
                        view! {
                            <div class="pb-opts">
                                {opts.into_iter().map(|(k, n, a)| {
                                    let (k1, k2) = (k.clone(), k.clone());
                                    view! {
                                        <button type="button" class="pb-o" data-on=move || (via.get() == k1).then_some("") on:click=move |_| via.set(k2.clone())>
                                            <i></i><span><b>{n}</b><small>{a}</small></span>
                                        </button>
                                    }
                                }).collect_view()}
                                <button type="button" class="pb-o" data-on=move || (via.get() == "manual").then_some("") on:click=move |_| via.set("manual".into())>
                                    <i></i><span><b>"Already live"</b><small>"published by hand: enter its address"</small></span>
                                </button>
                                {list.is_empty().then(|| view! { <p class="bf-k">"No CMS connected. The owner connects WordPress or a webhook in "<a href="/connectors">"Connectors"</a>"."</p> })}
                            </div>
                        }
                    })}
                </Suspense>
                {move || if via.get() == "manual" {
                    view! { <label class="pb-f"><span>"Live at"</span><input type="url" class="pt-filter" placeholder="https://yoursite.pl/article" prop:value=move || url.get() on:input=move |e| url.set(event_target_value(&e))/></label> }.into_any()
                } else {
                    let dl = date_l.clone();
                    view! {
                        <label class="pb-f"><span>"As"</span>
                            <select class="pt-kind" prop:value=move || mode.get() on:change=move |e| mode.set(event_target_value(&e))>
                                <option value="draft">"A draft in the CMS"</option>
                                <option value="publish">"Published now"</option>
                                <option value="schedule" disabled=!has_date>{if has_date { format!("Scheduled for {dl}, 9:00") } else { "Scheduled (set a date first)".to_string() }}</option>
                            </select>
                        </label>
                        <label class="pb-f"><span>"Address slug"</span><input class="pt-filter" prop:value=move || slug.get() on:input=move |e| slug.set(event_target_value(&e))/></label>
                    }.into_any()
                }}
                {move || msg.get().map(|m| match m {
                    Ok(t) => view! { <p class="cn-msg">{t}</p> }.into_any(),
                    Err(e) => view! { <p class="error">{e}</p> }.into_any(),
                })}
                <div class="sh-foot">
                    {move || if msg.get().is_some_and(|m| m.is_ok()) {
                        view! { <button type="button" class="bf-btn bf-btn--primary" on:click=move |_| on_close.run(true)>"Done"</button> }.into_any()
                    } else {
                        view! {
                            <button type="button" class="bf-btn" on:click=move |_| on_close.run(false)>"Cancel"</button>
                            <button type="button" class="bf-btn bf-btn--primary" disabled=move || busy.get() || via.get().is_empty() || (via.get() == "manual" && url.get().trim().is_empty())
                                on:click=go>{move || if busy.get() { "Sending…".to_string() } else if via.get() == "manual" { "Mark as published".to_string() } else {
                                    match mode.get().as_str() { "publish" => "Publish now".to_string(), "schedule" => "Schedule".to_string(), _ => "Send as a draft".to_string() } }}</button>
                        }.into_any()
                    }}
                </div>
            </div>
        </div>
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Show {
    All,
    Mine,
    Status(&'static str),
}

#[component]
pub(super) fn ArticlesPage() -> impl IntoView {
    let tick = RwSignal::new(0u32);
    let data = Resource::new(move || tick.get(), |_| list_articles());
    let board = RwSignal::new(false);
    let show = RwSignal::new(Show::All);
    let query = RwSignal::new(String::new());
    let me = RwSignal::new(String::new());
    #[cfg(feature = "hydrate")]
    {
        if let Some(n) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()).and_then(|s| s.get_item("monoask.me").ok().flatten()) {
            me.set(n);
        }
    }
    let err = RwSignal::new(None::<String>);
    // the article whose publish form is open
    let publishing = RwSignal::new(None::<(String, String, Option<String>)>);
    let dragging = RwSignal::new(None::<String>);
    // the article whose share card is open: (id, title)
    let sharing = RwSignal::new(None::<(String, String)>);

    let save = move |id: String, status: Option<String>, author: Option<String>, date: Option<String>| {
        leptos::task::spawn_local(async move {
            match update_article(id, status, author, date).await {
                Ok(()) => { err.set(None); tick.update(|t| *t += 1); }
                Err(e) => err.set(Some(plain_error(&e))),
            }
        });
    };

    view! {
        <div class="ar">
            <header class="gp-head ar-head">
                <div>
                    <h1>"Articles"</h1>
                    <span class="bf-k">"Every article from idea to published: who has it, when it goes out and how it does."</span>
                </div>
                <div class="rs-seg" role="tablist" aria-label="View">
                    <button type="button" class="rs-seg__o" data-on=move || (!board.get()).then_some("") on:click=move |_| board.set(false)>"Table"</button>
                    <button type="button" class="rs-seg__o" data-on=move || board.get().then_some("") on:click=move |_| board.set(true)>"Board"</button>
                </div>
            </header>
            {move || err.get().map(|e| view! { <p class="error">{e}</p> })}
            {move || sharing.get().map(|(id, title)| view! { <ShareCard id title on_close=Callback::new(move |_| sharing.set(None))/> })}
            {move || publishing.get().map(|(id, title, date)| view! {
                <PublishCard id title date on_close=Callback::new(move |done: bool| { publishing.set(None); if done { tick.update(|t| *t += 1); } })/>
            })}
            <Transition fallback=|| view! { <p class="bf-k">"Loading…"</p> }>
                {move || data.get().map(|r| match r {
                    Err(e) => view! { <p class="error">{plain_error(&e)}</p> }.into_any(),
                    Ok(o) if o.items.is_empty() => view! {
                        <p class="bf-card bf-empty gp-empty">"No articles yet. Every content brief becomes one: create briefs from a research result."</p>
                    }.into_any(),
                    Ok(o) => {
                        let can = o.can_write;
                        let items = StoredValue::new(o.items);
                        let count = move |f: Show| items.with_value(|v| v.iter().filter(|a| passes(a, f, &me.get(), "")).count());
                        let visible = move || items.with_value(|v| v.iter().filter(|a| passes(a, show.get(), &me.get(), &query.get())).cloned().collect::<Vec<_>>());
                        view! {
                            <section class="bf-card ar-card">
                                <div class="ar-bar">
                                    <input type="search" class="pt-filter" placeholder="Search articles" aria-label="Search articles"
                                        prop:value=move || query.get() on:input=move |e| query.set(event_target_value(&e))/>
                                    <div class="rs-seg" role="tablist" aria-label="Show">
                                        <button type="button" class="rs-seg__o" data-on=move || (show.get() == Show::All).then_some("") on:click=move |_| show.set(Show::All)>"All "<span class="rs-n">{move || count(Show::All)}</span></button>
                                        <button type="button" class="rs-seg__o" title="Articles whose author is the name you set" data-on=move || (show.get() == Show::Mine).then_some("") on:click=move |_| show.set(Show::Mine)>"Mine "<span class="rs-n">{move || count(Show::Mine)}</span></button>
                                        {STATUSES.iter().skip(2).map(|(k, l)| {
                                            let k: &'static str = k;
                                            view! { <button type="button" class="rs-seg__o" data-on=move || (show.get() == Show::Status(k)).then_some("") on:click=move |_| show.set(Show::Status(k))>{*l}" "<span class="rs-n">{move || count(Show::Status(k))}</span></button> }
                                        }).collect_view()}
                                    </div>
                                    <label class="ar-me" title="Your name, so Mine can find your articles; kept in this browser">
                                        "I am"
                                        <input type="text" placeholder="your name" prop:value=move || me.get()
                                            on:change=move |e| {
                                                let v = event_target_value(&e);
                                                #[cfg(feature = "hydrate")]
                                                if let Some(s) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) { let _ = s.set_item("monoask.me", &v); }
                                                me.set(v);
                                            }/>
                                    </label>
                                </div>

                                // ---- table ----
                                <div hidden=move || board.get()>
                                    <table class="ar-t">
                                        <thead><tr><th>"Article"</th><th>"Status"</th><th>"Author"</th><th>"Publish"</th><th>"Result"</th><th></th></tr></thead>
                                        <tbody>
                                            {move || visible().into_iter().map(|a| {
                                                let (id1, id2, id3, id4) = (a.id.clone(), a.id.clone(), a.id.clone(), a.id.clone());
                                                let is_pub = a.status == "published";
                                                view! {
                                                    <tr data-st=a.status.clone()>
                                                        <td class="ar-ti">
                                                            {match a.brief_id.clone() {
                                                                Some(b) => view! { <a href=format!("/brief/{b}")>{a.title.clone()}</a> }.into_any(),
                                                                None => view! { <span>{a.title.clone()}</span> }.into_any(),
                                                            }}
                                                            <small>{a.search_keyword.clone().map(|k| format!("{k} · ")).unwrap_or_default()}{format!("updated {}", a.updated)}</small>
                                                        </td>
                                                        <td>
                                                            {if can && !is_pub {
                                                                view! {
                                                                    <span class="ar-st" data-s=a.status.clone()><i></i>
                                                                        <select aria-label="Status" on:change=move |e| save(id1.clone(), Some(event_target_value(&e)), None, None)>
                                                                            {STATUSES.iter().take(4).map(|(k, l)| view! { <option value=*k selected=*k == a.status>{*l}</option> }).collect_view()}
                                                                        </select>
                                                                    </span>
                                                                }.into_any()
                                                            } else {
                                                                view! { <span class="ar-st" data-s=a.status.clone()><i></i>{status_label(&a.status)}</span> }.into_any()
                                                            }}
                                                        </td>
                                                        <td>
                                                            <input class="ar-in" type="text" placeholder="unassigned" disabled=!can prop:value=a.author.clone().unwrap_or_default()
                                                                on:change=move |e| save(id2.clone(), None, Some(event_target_value(&e)), None)/>
                                                        </td>
                                                        <td>
                                                            <input class="ar-in ar-date" type="date" disabled=!can || is_pub prop:value=a.publish_at.clone().unwrap_or_default()
                                                                on:change=move |e| save(id3.clone(), None, None, Some(event_target_value(&e)))/>
                                                        </td>
                                                        <td class="ar-res">
                                                            {match (a.url.clone(), a.rank, a.cited) {
                                                                (Some(u), r, c) => view! {
                                                                    <a href=u.clone() target="_blank" rel="noreferrer" title=u.clone()>{crate::aeo::normalise_domain(&u)}</a>
                                                                    <span>{match (r, c) {
                                                                        (None, None) => " · first check pending".to_string(),
                                                                        (r, c) => format!(" · {}{}", r.map(|r| format!("#{r} on Google")).unwrap_or_else(|| "not in the top 100".into()), match c { Some(true) => " · cited by AI", Some(false) => " · not cited", None => "" }),
                                                                    }}</span>
                                                                }.into_any(),
                                                                _ => view! { <span class="bf-k">"–"</span> }.into_any(),
                                                            }}
                                                        </td>
                                                        <td class="ar-act">
                                                            {can.then(|| {
                                                                let sh = (a.id.clone(), a.title.clone());
                                                                view! { <button type="button" class="bf-btn ar-share" on:click=move |_| sharing.set(Some(sh.clone()))>"Share"</button> }
                                                            })}
                                                            {(can && !is_pub).then(|| {
                                                                let pb = (id4.clone(), a.title.clone(), a.publish_at.clone());
                                                                view! { <button type="button" class="bf-btn" on:click=move |_| publishing.set(Some(pb.clone()))>"Publish…"</button> }
                                                            })}
                                                        </td>
                                                    </tr>
                                                }
                                            }).collect_view()}
                                        </tbody>
                                    </table>
                                    {move || visible().is_empty().then(|| view! { <p class="bf-k ar-none">"No articles match."</p> })}
                                </div>

                                // ---- board ----
                                <div class="ar-board" hidden=move || !board.get()>
                                    {STATUSES.iter().map(|(k, l)| {
                                        let k: &'static str = k;
                                        let col = move || visible().into_iter().filter(|a| a.status == k).collect::<Vec<_>>();
                                        view! {
                                            <div class="ar-col" data-drop=move || dragging.get().is_some().then_some("")
                                                on:dragover=move |e| { if k != "published" { e.prevent_default(); } }
                                                on:drop=move |e| {
                                                    e.prevent_default();
                                                    if let Some(id) = dragging.get_untracked() { if k != "published" { save(id, Some(k.to_string()), None, None); } }
                                                    dragging.set(None);
                                                }>
                                                <h4>{*l}<em>{move || col().len()}</em></h4>
                                                {move || col().into_iter().map(|a| {
                                                    let id = a.id.clone();
                                                    let draggable = can && a.status != "published";
                                                    view! {
                                                        <div class="ar-kc" draggable=if draggable { "true" } else { "false" }
                                                            on:dragstart=move |_| dragging.set(Some(id.clone()))
                                                            on:dragend=move |_| dragging.set(None)>
                                                            {match a.brief_id.clone() {
                                                                Some(b) => view! { <a href=format!("/brief/{b}")>{a.title.clone()}</a> }.into_any(),
                                                                None => view! { <b>{a.title.clone()}</b> }.into_any(),
                                                            }}
                                                            <span class="ar-kc__m">
                                                                <span>{a.publish_at.clone().map(|d| short_date(&d)).or(a.search_keyword.clone()).unwrap_or_default()}</span>
                                                                <span>{a.author.clone().unwrap_or_default()}</span>
                                                            </span>
                                                            {a.rank.map(|r| view! { <span class="ar-kc__r">{format!("#{r} on Google")}</span> })}
                                                        </div>
                                                    }
                                                }).collect_view()}
                                            </div>
                                        }
                                    }).collect_view()}
                                </div>
                            </section>
                        }.into_any()
                    }
                })}
            </Transition>
        </div>
    }
}

fn passes(a: &ArticleItem, f: Show, me: &str, q: &str) -> bool {
    let q = q.trim().to_lowercase();
    let hit = q.is_empty() || a.title.to_lowercase().contains(&q) || a.topic.to_lowercase().contains(&q)
        || a.author.as_deref().is_some_and(|x| x.to_lowercase().contains(&q));
    hit && match f {
        Show::All => true,
        Show::Mine => !me.trim().is_empty() && a.author.as_deref().is_some_and(|x| x.trim().eq_ignore_ascii_case(me.trim())),
        Show::Status(s) => a.status == s,
    }
}

/// 2026-11-26 as "Nov 26"
fn short_date(d: &str) -> String {
    const M: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let mut p = d.split('-').skip(1);
    match (p.next().and_then(|m| m.parse::<usize>().ok()), p.next().and_then(|x| x.parse::<u32>().ok())) {
        (Some(m), Some(day)) if (1..=12).contains(&m) => format!("{} {day}", M[m - 1]),
        _ => d.to_string(),
    }
}
