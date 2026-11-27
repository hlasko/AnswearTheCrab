//! Connectors: where the project's articles go. WordPress and a signed
//! webhook work today; the rest are listed as what comes next. Only the
//! owner connects or changes them; the secrets never come back to the page.

use super::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Default)]
pub struct ConnectorInfo {
    pub kind: String,
    pub connected: bool,
    /// WordPress site, or the webhook address
    pub address: String,
    /// WordPress user
    pub user: String,
    pub has_secret: bool,
    pub last_ok: Option<String>,
    pub last_error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Connectors {
    pub list: Vec<ConnectorInfo>,
    pub owner: bool,
}

#[server(ListConnectors, "/api")]
pub async fn list_connectors() -> Result<Connectors, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    let owner = ssr::ctx()?.role == "owner";
    let rows: Vec<(String, serde_json::Value, bool, Option<chrono::DateTime<chrono::Utc>>, Option<String>)> = sqlx::query_as(
        "select kind, config, secret is not null, last_ok_at, last_error from connectors where project_id = $1",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    let get = |v: &serde_json::Value, k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string();
    Ok(Connectors {
        list: rows
            .into_iter()
            .map(|r| ConnectorInfo {
                address: get(&r.1, if r.0 == "wordpress" { "site" } else { "url" }),
                user: get(&r.1, "user"),
                kind: r.0,
                connected: true,
                has_secret: r.2,
                last_ok: r.3.map(ssr::humanise_age),
                last_error: r.4,
            })
            .collect(),
        owner,
    })
}

#[cfg(feature = "ssr")]
fn owner() -> Result<uuid::Uuid, ServerFnError> {
    let c = ssr::ctx()?;
    if c.role != "owner" {
        return Err(ServerFnError::new("only the project owner can change connectors"));
    }
    Ok(c.project_id)
}

#[cfg(feature = "ssr")]
async fn stored_secret(pool: &sqlx::PgPool, project: uuid::Uuid, kind: &str) -> Result<Option<String>, ServerFnError> {
    let s: Option<Option<String>> = sqlx::query_scalar("select secret from connectors where project_id = $1 and kind = $2")
        .bind(project)
        .bind(kind)
        .fetch_optional(pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    match s.flatten() {
        Some(x) => crate::connectors::open(&x).map(Some).map_err(|e| ServerFnError::new(e.to_string())),
        None => Ok(None),
    }
}

/// Connects WordPress: tries the credentials first, stores them only if
/// the site accepts them. An empty password keeps the stored one.
#[server(SaveWordpress, "/api")]
pub async fn save_wordpress(site: String, user: String, password: String) -> Result<String, ServerFnError> {
    let st = ssr::state()?;
    let project = owner()?;
    let site = site.trim().trim_end_matches('/').to_string();
    if !site.contains('.') || user.trim().is_empty() {
        return Err(ServerFnError::new("enter the site address and the user"));
    }
    let password = if password.trim().is_empty() {
        stored_secret(&st.pool, project, "wordpress").await?.ok_or_else(|| ServerFnError::new("enter the application password"))?
    } else {
        password.trim().to_string()
    };
    let who = crate::connectors::wordpress_test(&site, user.trim(), &password)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    let sealed = crate::connectors::seal(&password).map_err(|e| ServerFnError::new(e.to_string()))?;
    sqlx::query(
        "insert into connectors (project_id, kind, config, secret, last_ok_at, last_error) values ($1, 'wordpress', $2, $3, now(), null)
         on conflict (project_id, kind) do update set config = excluded.config, secret = excluded.secret, last_ok_at = now(), last_error = null",
    )
    .bind(project)
    .bind(serde_json::json!({ "site": site, "user": user.trim() }))
    .bind(sealed)
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(format!("Connected as {who}."))
}

/// Connects a webhook: sends it a signed test event first.
#[server(SaveWebhook, "/api")]
pub async fn save_webhook(url: String, secret: String) -> Result<String, ServerFnError> {
    let st = ssr::state()?;
    let project = owner()?;
    let url = url.trim().to_string();
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err(ServerFnError::new("the webhook address starts with https://"));
    }
    let secret = if secret.trim().is_empty() { stored_secret(&st.pool, project, "webhook").await? } else { Some(secret.trim().to_string()) };
    crate::connectors::webhook_send(&url, secret.as_deref(), &serde_json::json!({ "event": "ping" }))
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    let sealed = match &secret {
        Some(s) => Some(crate::connectors::seal(s).map_err(|e| ServerFnError::new(e.to_string()))?),
        None => None,
    };
    sqlx::query(
        "insert into connectors (project_id, kind, config, secret, last_ok_at) values ($1, 'webhook', $2, $3, now())
         on conflict (project_id, kind) do update set config = excluded.config, secret = excluded.secret, last_ok_at = now(), last_error = null",
    )
    .bind(project)
    .bind(serde_json::json!({ "url": url }))
    .bind(sealed)
    .execute(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok("The webhook answered the test event.".into())
}

#[server(RemoveConnector, "/api")]
pub async fn remove_connector(kind: String) -> Result<(), ServerFnError> {
    let st = ssr::state()?;
    let project = owner()?;
    sqlx::query("delete from connectors where project_id = $1 and kind = $2")
        .bind(project)
        .bind(kind)
        .execute(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

/// Sends an article's newest draft through a connector. `mode` is "draft"
/// (a draft in the CMS), "publish" (live now) or "schedule" (live on the
/// article's publish date). A live address goes to Pages for tracking.
#[server(PublishArticle, "/api")]
pub async fn publish_article(id: String, via: String, mode: String, slug: String) -> Result<String, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    let project = ssr::writer()?;
    let err = |e: sqlx::Error| ServerFnError::new(e.to_string());
    let head: Option<(String, Option<chrono::NaiveDate>, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "select a.topic, a.publish_at, a.cms, a.cms_ref,
                (select d.content from drafts d where d.brief_id = a.brief_id and d.status = 'done' and d.kind = 'article'
                  order by d.created_at desc limit 1)
           from articles a where a.id = $1 and a.project_id = $2",
    )
    .bind(uid)
    .bind(project)
    .fetch_optional(&st.pool)
    .await
    .map_err(err)?;
    let Some((topic, publish_at, cms, cms_ref, content)) = head else { return Err(ServerFnError::new("article not found")) };
    let Some(md) = content else { return Err(ServerFnError::new("this article has no finished draft to publish yet")) };
    // the first heading is the title, the rest is the body
    let (title, body) = match md.trim_start().strip_prefix("# ") {
        Some(rest) => {
            let (t, b) = rest.split_once('\n').unwrap_or((rest, ""));
            (t.trim().to_string(), b.to_string())
        }
        None => (topic.clone(), md.clone()),
    };
    let html = crate::markdown::to_html(&body);
    let (status, date) = match mode.as_str() {
        "draft" => ("draft", None),
        "publish" => ("publish", None),
        "schedule" => {
            let d = publish_at.ok_or_else(|| ServerFnError::new("set a publish date first, in Articles or the Calendar"))?;
            ("future", d.and_hms_opt(9, 0, 0).map(|t| format!("{}Z", t.format("%Y-%m-%dT%H:%M:%S"))))
        }
        _ => return Err(ServerFnError::new("unknown mode")),
    };
    let slug = slug.trim().to_string();
    let aid = id.clone();
    let post = crate::connectors::Post { title: &title, html: &html, markdown: &body, slug: &slug, topic: &topic, status, date, article_id: &aid };
    let cfg: Option<(serde_json::Value,)> = sqlx::query_as("select config from connectors where project_id = $1 and kind = $2")
        .bind(project)
        .bind(&via)
        .fetch_optional(&st.pool)
        .await
        .map_err(err)?;
    let Some((cfg,)) = cfg else { return Err(ServerFnError::new("that connector is not set up; the owner connects it in Connectors")) };
    let secret = stored_secret(&st.pool, project, &via).await?;
    let get = |k: &str| cfg.get(k).and_then(|x| x.as_str()).unwrap_or_default().to_string();
    let result = match via.as_str() {
        "wordpress" => {
            let pw = secret.ok_or_else(|| ServerFnError::new("the WordPress password is missing; reconnect it"))?;
            // the same post again, not a second one, when it went to WordPress before
            let again = (cms.as_deref() == Some("wordpress")).then_some(cms_ref.as_deref()).flatten();
            crate::connectors::wordpress_publish(&get("site"), &get("user"), &pw, &post, again).await
        }
        "webhook" => crate::connectors::webhook_send(&get("url"), secret.as_deref(), &crate::connectors::post_payload(&post)).await,
        _ => return Err(ServerFnError::new("unknown connector")),
    };
    let done = match result {
        Ok(d) => d,
        Err(e) => {
            let _ = sqlx::query("update connectors set last_error = $3 where project_id = $1 and kind = $2")
                .bind(project).bind(&via).bind(e.to_string()).execute(&st.pool).await;
            return Err(ServerFnError::new(e.to_string()));
        }
    };
    sqlx::query(
        "update articles set cms = $3, cms_ref = coalesce($4, cms_ref),
                status = case when $5 = 'future' then 'scheduled' else status end, updated_at = now()
          where id = $1 and project_id = $2",
    )
    .bind(uid)
    .bind(project)
    .bind(&via)
    .bind(&done.reference)
    .bind(status)
    .execute(&st.pool)
    .await
    .map_err(err)?;
    sqlx::query("update connectors set last_ok_at = now(), last_error = null where project_id = $1 and kind = $2")
        .bind(project).bind(&via).execute(&st.pool).await.map_err(err)?;
    match done.url {
        Some(u) => {
            super::articles_page::mark_published(id, u.clone()).await?;
            Ok(format!("Live at {u}. Pages will check it every week."))
        }
        None if status == "draft" => Ok("Sent as a draft.".into()),
        None if status == "future" => Ok("Scheduled in the CMS.".into()),
        None => Ok("Sent.".into()),
    }
}

const KINDS: [(&str, &str, &str, &str, bool); 6] = [
    ("wordpress", "W", "WordPress", "REST API with an application password. Sends drafts, publishes, or schedules for the article's date.", true),
    ("webhook", "↗", "Webhook", "Sends the article as signed JSON to any address: Make, Zapier, n8n or your own script.", true),
    ("export", "↓", "Export", "Markdown or Copy for Docs from the draft, for pasting by hand. Always on.", true),
    ("webflow", "Wf", "Webflow", "CMS API into a collection you choose.", false),
    ("ghost", "G", "Ghost", "Admin API key; posts as draft or scheduled.", false),
    ("headless", "C", "Contentful · Sanity · Strapi", "Writes to a content type with the fields mapped.", false),
];

#[component]
pub(super) fn ConnectorsPage() -> impl IntoView {
    let tick = RwSignal::new(0u32);
    let data = Resource::new(move || tick.get(), |_| list_connectors());
    let open = RwSignal::new(None::<&'static str>);
    let msg = RwSignal::new(None::<Result<String, String>>);
    let busy = RwSignal::new(false);
    let (a, b, c) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(String::new()));
    let run = move |f: std::pin::Pin<Box<dyn std::future::Future<Output = Result<String, ServerFnError>>>>| {
        busy.set(true);
        msg.set(None);
        leptos::task::spawn_local(async move {
            let r = f.await.map_err(|e| plain_error(&e));
            if r.is_ok() { c.set(String::new()); tick.update(|t| *t += 1); }
            msg.set(Some(r));
            busy.set(false);
        });
    };

    view! {
        <div class="cn">
            <header class="gp-head">
                <h1>"Connectors"</h1>
                <span class="bf-k">"Where this project's articles go. Only the owner connects them; passwords are stored encrypted and never shown again."</span>
            </header>
            <Transition fallback=|| view! { <p class="bf-k">"Loading…"</p> }>
                {move || data.get().map(|r| match r {
                    Err(e) => view! { <p class="error">{plain_error(&e)}</p> }.into_any(),
                    Ok(cs) => {
                        let owner = cs.owner;
                        let list = StoredValue::new(cs.list);
                        let info = move |k: &str| list.with_value(|l| l.iter().find(|x| x.kind == k).cloned());
                        view! {
                            <div class="cn-grid">
                                {KINDS.iter().map(|(k, logo, name, about, live)| {
                                    let k: &'static str = k;
                                    let i = info(k);
                                    let on = i.is_some() || k == "export";
                                    view! {
                                        <div class="bf-card cn-c" data-on=on.then_some("") data-soon=(!live).then_some("")>
                                            <div class="cn-c__h"><span class="cn-logo">{*logo}</span><b>{*name}</b></div>
                                            <p>{*about}</p>
                                            {i.as_ref().and_then(|i| i.last_error.clone()).map(|e| view! { <p class="error cn-err">{format!("Last try failed: {e}")}</p> })}
                                            <div class="cn-c__f">
                                                {match (&i, k, live) {
                                                    (_, _, false) => view! { <span class="bf-k">"next"</span> }.into_any(),
                                                    (_, "export", _) => view! { <span class="cn-ok"><i></i>"always on"</span> }.into_any(),
                                                    (Some(i), _, _) => view! { <span class="cn-ok" title=i.address.clone()><i></i>{format!("{} · {}", crate::aeo::normalise_domain(&i.address), i.last_ok.clone().map(|t| format!("ok {t}")).unwrap_or_default())}</span> }.into_any(),
                                                    (None, _, _) => view! { <span class="bf-k">"not connected"</span> }.into_any(),
                                                }}
                                                {(owner && *live && k != "export").then(|| {
                                                    let i2 = i.clone();
                                                    view! {
                                                        <button type="button" class="bf-btn" on:click=move |_| {
                                                            msg.set(None);
                                                            a.set(i2.as_ref().map(|x| x.address.clone()).unwrap_or_default());
                                                            b.set(i2.as_ref().map(|x| x.user.clone()).unwrap_or_default());
                                                            c.set(String::new());
                                                            open.set(if open.get_untracked() == Some(k) { None } else { Some(k) });
                                                        }>{if i.is_some() { "Settings" } else { "Connect" }}</button>
                                                    }
                                                })}
                                            </div>
                                        </div>
                                    }
                                }).collect_view()}
                            </div>
                            {move || open.get().map(|k| {
                                let i = info(k);
                                let connected = i.is_some();
                                let has_secret = i.as_ref().is_some_and(|x| x.has_secret);
                                view! {
                                    <section class="bf-card cn-form">
                                        <h3>{if k == "wordpress" { "Connect WordPress" } else { "Connect a webhook" }}</h3>
                                        {if k == "wordpress" {
                                            view! {
                                                <p class="bf-k">"In WordPress: Users → Profile → Application Passwords. Create one for monoask and paste it here."</p>
                                                <label><span>"Site"</span><input class="pt-filter" placeholder="https://blog.example.pl" prop:value=move || a.get() on:input=move |e| a.set(event_target_value(&e))/></label>
                                                <label><span>"User"</span><input class="pt-filter" placeholder="editor" prop:value=move || b.get() on:input=move |e| b.set(event_target_value(&e))/></label>
                                                <label><span>"Application password"</span><input class="pt-filter" type="password" autocomplete="new-password"
                                                    placeholder=if has_secret { "stored · leave empty to keep it" } else { "xxxx xxxx xxxx xxxx" }
                                                    prop:value=move || c.get() on:input=move |e| c.set(event_target_value(&e))/></label>
                                            }.into_any()
                                        } else {
                                            view! {
                                                <p class="bf-k">"Each publish is POSTed as JSON (title, html, markdown, slug, publish_at). With a secret, the body is signed: X-Monoask-Signature: sha256=HMAC. Reply {\"url\": \"…\"} to mark the article live."</p>
                                                <label><span>"Address"</span><input class="pt-filter" placeholder="https://hook.make.com/…" prop:value=move || a.get() on:input=move |e| a.set(event_target_value(&e))/></label>
                                                <label><span>"Signing secret"</span><input class="pt-filter" type="password" autocomplete="new-password"
                                                    placeholder=if has_secret { "stored · leave empty to keep it" } else { "optional" }
                                                    prop:value=move || c.get() on:input=move |e| c.set(event_target_value(&e))/></label>
                                            }.into_any()
                                        }}
                                        {move || msg.get().map(|m| match m {
                                            Ok(t) => view! { <p class="cn-msg">{t}</p> }.into_any(),
                                            Err(e) => view! { <p class="error">{e}</p> }.into_any(),
                                        })}
                                        <div class="cn-acts">
                                            <button type="button" class="bf-btn bf-btn--primary" disabled=move || busy.get()
                                                on:click=move |_| {
                                                    if k == "wordpress" { run(Box::pin(save_wordpress(a.get_untracked(), b.get_untracked(), c.get_untracked()))) }
                                                    else { run(Box::pin(save_webhook(a.get_untracked(), c.get_untracked()))) }
                                                }>{move || if busy.get() { "Testing…" } else { "Test and save" }}</button>
                                            {connected.then(|| view! {
                                                <button type="button" class="bf-btn" disabled=move || busy.get()
                                                    on:click=move |_| { open.set(None); run(Box::pin(async move { remove_connector(k.to_string()).await.map(|_| "Disconnected.".to_string()) })) }>"Disconnect"</button>
                                            })}
                                            <button type="button" class="bf-btn" on:click=move |_| open.set(None)>"Close"</button>
                                        </div>
                                    </section>
                                }
                            })}
                        }.into_any()
                    }
                })}
            </Transition>
        </div>
    }
}
