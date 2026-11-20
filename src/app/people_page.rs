//! People: who works in the project and in what role, and who is invited.
//!
//! A project role sets what someone sees by default. A guest sees nothing
//! but the articles shared with them; sharing happens on the article. Only
//! the owner changes roles or invites; an invitation to an address that has
//! not signed in yet waits until someone signs in with it.

use super::*;
use serde::{Deserialize, Serialize};

/// The roles in order, with what each may do.
pub(super) const ROLES: [(&str, &str, &str); 5] = [
    ("owner", "Owner", "everything: people, connectors, billing"),
    ("editor", "Editor", "all articles and research: write, schedule, publish"),
    ("reviewer", "Reviewer", "reads everything, moves articles through review"),
    ("viewer", "Viewer", "reads everything, changes nothing"),
    ("guest", "Guest", "only the articles shared with them"),
];

pub(super) fn role_label(r: &str) -> &'static str {
    ROLES.iter().find(|x| x.0 == r).map(|x| x.1).unwrap_or("Viewer")
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Member {
    pub user_id: String,
    pub name: Option<String>,
    pub email: Option<String>,
    pub role: String,
    /// Articles shared with them by email
    pub shared: i64,
    pub you: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Invite {
    pub email: String,
    pub role: String,
    pub shared: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct People {
    pub members: Vec<Member>,
    pub invites: Vec<Invite>,
    pub owner: bool,
}

#[cfg(feature = "ssr")]
fn owner_only() -> Result<(uuid::Uuid, Option<uuid::Uuid>), ServerFnError> {
    let c = ssr::ctx()?;
    if c.role != "owner" {
        return Err(ServerFnError::new("only the project owner can change people"));
    }
    Ok((c.project_id, c.user_id))
}

#[cfg(feature = "ssr")]
fn clean_email(e: &str) -> Result<String, ServerFnError> {
    let e = e.trim().to_lowercase();
    if e.len() < 5 || !e.contains('@') || !e.contains('.') || e.contains(' ') {
        return Err(ServerFnError::new("that does not look like an email address"));
    }
    Ok(e)
}

#[server(ListPeople, "/api")]
pub async fn list_people() -> Result<People, ServerFnError> {
    let st = ssr::state()?;
    let project = ssr::project()?;
    let c = ssr::ctx()?;
    let err = |e: sqlx::Error| ServerFnError::new(e.to_string());
    let rows: Vec<(uuid::Uuid, Option<String>, Option<String>, String, i64)> = sqlx::query_as(
        "select u.id, u.name, u.email, m.role,
                (select count(*) from article_shares s join articles a on a.id = s.article_id
                  where a.project_id = m.project_id and lower(s.email) = lower(u.email))
           from project_members m join users u on u.id = m.user_id
          where m.project_id = $1
          order by case m.role when 'owner' then 0 when 'editor' then 1 when 'reviewer' then 2
                               when 'viewer' then 3 else 4 end, m.created_at",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(err)?;
    let invites: Vec<(String, String, i64)> = sqlx::query_as(
        "select i.email, i.role,
                (select count(*) from article_shares s join articles a on a.id = s.article_id
                  where a.project_id = i.project_id and lower(s.email) = lower(i.email))
           from project_invites i where i.project_id = $1 order by i.created_at",
    )
    .bind(project)
    .fetch_all(&st.pool)
    .await
    .map_err(err)?;
    Ok(People {
        members: rows
            .into_iter()
            .map(|r| Member { you: Some(r.0) == c.user_id, user_id: r.0.to_string(), name: r.1, email: r.2, role: r.3, shared: r.4 })
            .collect(),
        invites: invites.into_iter().map(|i| Invite { email: i.0, role: i.1, shared: i.2 }).collect(),
        owner: c.role == "owner",
    })
}

/// Gives `email` a role in the project: at once when someone has signed in
/// with that address, otherwise as an invitation waiting for them.
#[cfg(feature = "ssr")]
pub(super) async fn grant(pool: &sqlx::PgPool, project: uuid::Uuid, by: Option<uuid::Uuid>, email: &str, role: &str, only_if_new: bool) -> Result<(), ServerFnError> {
    let err = |e: sqlx::Error| ServerFnError::new(e.to_string());
    let user: Option<uuid::Uuid> = sqlx::query_scalar("select id from users where lower(email) = lower($1)")
        .bind(email)
        .fetch_optional(pool)
        .await
        .map_err(err)?;
    match user {
        Some(u) => {
            let q = if only_if_new {
                "insert into project_members (project_id, user_id, role) values ($1, $2, $3) on conflict do nothing"
            } else {
                "insert into project_members (project_id, user_id, role) values ($1, $2, $3)
                 on conflict (project_id, user_id) do update set role = excluded.role"
            };
            sqlx::query(q).bind(project).bind(u).bind(role).execute(pool).await.map_err(err)?;
        }
        None => {
            let q = if only_if_new {
                "insert into project_invites (project_id, email, role, invited_by) values ($1, $2, $3, $4) on conflict do nothing"
            } else {
                "insert into project_invites (project_id, email, role, invited_by) values ($1, $2, $3, $4)
                 on conflict (project_id, email) do update set role = excluded.role"
            };
            sqlx::query(q).bind(project).bind(email).bind(role).bind(by).execute(pool).await.map_err(err)?;
        }
    }
    Ok(())
}

#[server(InvitePerson, "/api")]
pub async fn invite_person(email: String, role: String) -> Result<(), ServerFnError> {
    let st = ssr::state()?;
    let (project, me) = owner_only()?;
    let email = clean_email(&email)?;
    if !ROLES.iter().any(|r| r.0 == role) {
        return Err(ServerFnError::new("unknown role"));
    }
    grant(&st.pool, project, me, &email, &role, false).await
}

#[server(SetRole, "/api")]
pub async fn set_role(user_id: String, role: String) -> Result<(), ServerFnError> {
    let st = ssr::state()?;
    let (project, me) = owner_only()?;
    let uid = uuid::Uuid::parse_str(&user_id).map_err(|_| ServerFnError::new("bad id"))?;
    if !ROLES.iter().any(|r| r.0 == role) {
        return Err(ServerFnError::new("unknown role"));
    }
    if Some(uid) == me && role != "owner" {
        return Err(ServerFnError::new("make someone else owner first; a project needs one"));
    }
    sqlx::query("update project_members set role = $3 where project_id = $1 and user_id = $2")
        .bind(project)
        .bind(uid)
        .bind(&role)
        .execute(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

#[server(RemovePerson, "/api")]
pub async fn remove_person(user_id: Option<String>, email: Option<String>) -> Result<(), ServerFnError> {
    let st = ssr::state()?;
    let (project, me) = owner_only()?;
    let err = |e: sqlx::Error| ServerFnError::new(e.to_string());
    if let Some(u) = user_id.filter(|u| !u.is_empty()) {
        let uid = uuid::Uuid::parse_str(&u).map_err(|_| ServerFnError::new("bad id"))?;
        if Some(uid) == me {
            return Err(ServerFnError::new("you cannot remove yourself"));
        }
        // their article shares go with them
        sqlx::query(
            "delete from article_shares s using articles a, users u
              where a.id = s.article_id and a.project_id = $1 and u.id = $2 and lower(u.email) = lower(s.email)",
        )
        .bind(project)
        .bind(uid)
        .execute(&st.pool)
        .await
        .map_err(err)?;
        sqlx::query("delete from project_members where project_id = $1 and user_id = $2")
            .bind(project)
            .bind(uid)
            .execute(&st.pool)
            .await
            .map_err(err)?;
    }
    if let Some(e) = email.filter(|e| !e.is_empty()) {
        sqlx::query("delete from article_shares s using articles a where a.id = s.article_id and a.project_id = $1 and lower(s.email) = lower($2)")
            .bind(project)
            .bind(&e)
            .execute(&st.pool)
            .await
            .map_err(err)?;
        sqlx::query("delete from project_invites where project_id = $1 and lower(email) = lower($2)")
            .bind(project)
            .bind(&e)
            .execute(&st.pool)
            .await
            .map_err(err)?;
    }
    Ok(())
}

fn initials(name: &str) -> String {
    let i: String = name.split(|c: char| c.is_whitespace() || c == '.' || c == '@').filter(|w| !w.is_empty()).take(2).filter_map(|w| w.chars().next()).collect();
    i.to_uppercase()
}

#[component]
pub(super) fn PeoplePage() -> impl IntoView {
    let tick = RwSignal::new(0u32);
    let data = Resource::new(move || tick.get(), |_| list_people());
    let err = RwSignal::new(None::<String>);
    let email = RwSignal::new(String::new());
    let role = RwSignal::new("editor".to_string());
    let busy = RwSignal::new(false);
    let run = move |f: std::pin::Pin<Box<dyn std::future::Future<Output = Result<(), ServerFnError>>>>| {
        busy.set(true);
        leptos::task::spawn_local(async move {
            match f.await {
                Ok(()) => { err.set(None); tick.update(|t| *t += 1); }
                Err(e) => err.set(Some(plain_error(&e))),
            }
            busy.set(false);
        });
    };

    view! {
        <div class="pp">
            <header class="gp-head">
                <h1>"People"</h1>
                <span class="bf-k">"A project role sets what someone sees by default. Sharing an article gives one person that article alone."</span>
            </header>
            {move || err.get().map(|e| view! { <p class="error">{e}</p> })}
            <Transition fallback=|| view! { <p class="bf-k">"Loading…"</p> }>
                {move || data.get().map(|r| match r {
                    Err(e) => view! { <p class="error">{plain_error(&e)}</p> }.into_any(),
                    Ok(p) => {
                        let owner = p.owner;
                        view! {
                            {owner.then(|| view! {
                                <section class="bf-card pp-inv">
                                    <input type="email" class="pt-filter" placeholder="Email, e.g. anna@agency.pl" aria-label="Email to invite"
                                        prop:value=move || email.get() on:input=move |e| email.set(event_target_value(&e))/>
                                    <select class="pt-kind" aria-label="Role" prop:value=move || role.get() on:change=move |e| role.set(event_target_value(&e))>
                                        {ROLES.iter().skip(1).map(|r| view! { <option value=r.0>{r.1}</option> }).collect_view()}
                                    </select>
                                    <button type="button" class="bf-btn bf-btn--primary" disabled=move || busy.get() || email.get().trim().is_empty()
                                        on:click=move |_| { let (e, r) = (email.get_untracked(), role.get_untracked()); email.set(String::new()); run(Box::pin(invite_person(e, r))); }>
                                        "Invite"
                                    </button>
                                    <span class="bf-k">{move || ROLES.iter().find(|r| r.0 == role.get()).map(|r| r.2).unwrap_or("")}</span>
                                </section>
                            })}
                            <section class="bf-card pp-card">
                                <table class="ar-t">
                                    <thead><tr><th>"Person"</th><th>"Project role"</th><th>"Can"</th><th>"Articles shared"</th><th></th></tr></thead>
                                    <tbody>
                                        {p.members.into_iter().map(|m| {
                                            let name = m.name.clone().or(m.email.clone()).unwrap_or_else(|| "Local user".into());
                                            let (u1, u2) = (m.user_id.clone(), m.user_id.clone());
                                            let can = ROLES.iter().find(|r| r.0 == m.role).map(|r| r.2).unwrap_or("");
                                            view! {
                                                <tr>
                                                    <td><span class="pp-who"><span class="pp-av" data-r=m.role.clone()>{initials(&name)}</span>
                                                        <span><b>{name.clone()}</b><small>{if m.you { "you".to_string() } else { m.email.clone().unwrap_or_default() }}</small></span></span></td>
                                                    <td>{if owner && !m.you {
                                                        view! {
                                                            <select class="pp-role" aria-label="Role" on:change=move |e| run(Box::pin(set_role(u1.clone(), event_target_value(&e))))>
                                                                {ROLES.iter().map(|r| view! { <option value=r.0 selected=r.0 == m.role>{r.1}</option> }).collect_view()}
                                                            </select>
                                                        }.into_any()
                                                    } else {
                                                        view! { <span>{role_label(&m.role)}</span> }.into_any()
                                                    }}</td>
                                                    <td class="bf-k">{can}</td>
                                                    <td>{if m.shared > 0 { m.shared.to_string() } else { "–".into() }}</td>
                                                    <td class="ar-act">{(owner && !m.you).then(|| view! {
                                                        <button type="button" class="bf-btn" on:click=move |_| run(Box::pin(remove_person(Some(u2.clone()), None)))>"Remove"</button>
                                                    })}</td>
                                                </tr>
                                            }
                                        }).collect_view()}
                                        {p.invites.into_iter().map(|i| {
                                            let e1 = i.email.clone();
                                            view! {
                                                <tr class="pp-pending">
                                                    <td><span class="pp-who"><span class="pp-av" data-r="invite">{initials(&i.email)}</span>
                                                        <span><b>{i.email.clone()}</b><small>"invited · joins on first sign-in"</small></span></span></td>
                                                    <td>{role_label(&i.role)}</td>
                                                    <td class="bf-k">{ROLES.iter().find(|r| r.0 == i.role).map(|r| r.2).unwrap_or("")}</td>
                                                    <td>{if i.shared > 0 { i.shared.to_string() } else { "–".into() }}</td>
                                                    <td class="ar-act">{owner.then(|| view! {
                                                        <button type="button" class="bf-btn" on:click=move |_| run(Box::pin(remove_person(None, Some(e1.clone()))))>"Cancel invite"</button>
                                                    })}</td>
                                                </tr>
                                            }
                                        }).collect_view()}
                                    </tbody>
                                </table>
                            </section>
                        }.into_any()
                    }
                })}
            </Transition>
        </div>
    }
}
