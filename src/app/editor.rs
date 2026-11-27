//! Editing a draft in place, as the article it is, and commenting on it.
//!
//! The editor is the rendered article made editable, with a short toolbar:
//! headings, paragraph, bold, list. Saving turns the page back into the same
//! markdown the app writes and stores it as a new version, so nothing is
//! lost. A selected passage can be rewritten by the model from a one-line
//! instruction, or commented on; comments are kept per brief and shown as
//! marks in the text and a list beside it.

use super::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Comment {
    pub id: String,
    pub quote: String,
    pub body: String,
    pub author: String,
    pub resolved: bool,
    pub age: String,
}

#[cfg(feature = "ssr")]
async fn brief_of_draft(pool: &sqlx::PgPool, draft: uuid::Uuid) -> Result<uuid::Uuid, ServerFnError> {
    sqlx::query_scalar("select brief_id from drafts where id = $1")
        .bind(draft)
        .fetch_optional(pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
        .ok_or_else(|| ServerFnError::new("not found"))
}

/// Who may comment: anyone who can edit, reviewers, and guests given
/// comment or edit access. Viewers and view-only guests read.
#[cfg(feature = "ssr")]
async fn may_comment(pool: &sqlx::PgPool, brief: uuid::Uuid) -> Result<(), ServerFnError> {
    let c = ssr::ctx()?;
    if c.is_guest() {
        return match ssr::shared_access(pool, brief).await?.as_deref() {
            Some("edit") | Some("comment") => Ok(()),
            _ => Err(ServerFnError::new("this article is shared with you to read only")),
        };
    }
    ssr::own_brief(pool, brief).await?;
    if c.role == "viewer" {
        return Err(ServerFnError::new("viewers read; ask the owner for reviewer access to comment"));
    }
    Ok(())
}

#[server(ListComments, "/api")]
pub async fn list_comments(draft_id: String) -> Result<Vec<Comment>, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&draft_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::draft_access(&st.pool, uid, false).await?;
    let brief = brief_of_draft(&st.pool, uid).await?;
    let rows: Vec<(uuid::Uuid, String, String, String, bool, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "select id, quote, body, author, resolved, created_at from draft_comments where brief_id = $1 order by created_at",
    )
    .bind(brief)
    .fetch_all(&st.pool)
    .await
    .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(rows.into_iter().map(|r| Comment { id: r.0.to_string(), quote: r.1, body: r.2, author: r.3, resolved: r.4, age: ssr::humanise_age(r.5) }).collect())
}

#[server(AddComment, "/api")]
pub async fn add_comment(draft_id: String, quote: String, body: String) -> Result<(), ServerFnError> {
    let uid = uuid::Uuid::parse_str(&draft_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    let brief = brief_of_draft(&st.pool, uid).await?;
    may_comment(&st.pool, brief).await?;
    let (quote, body) = (quote.trim().to_string(), body.trim().to_string());
    if quote.is_empty() || body.is_empty() {
        return Err(ServerFnError::new("select a passage and write the comment"));
    }
    let c = ssr::ctx()?;
    let author: Option<String> = match c.user_id {
        Some(u) => sqlx::query_scalar("select coalesce(name, email) from users where id = $1")
            .bind(u)
            .fetch_optional(&st.pool)
            .await
            .map_err(|e| ServerFnError::new(e.to_string()))?
            .flatten(),
        None => None,
    };
    sqlx::query("insert into draft_comments (brief_id, quote, body, author) values ($1, $2, $3, $4)")
        .bind(brief)
        .bind(quote.chars().take(400).collect::<String>())
        .bind(body.chars().take(2000).collect::<String>())
        .bind(author.unwrap_or_else(|| "You".into()))
        .execute(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

#[server(ResolveComment, "/api")]
pub async fn resolve_comment(id: String, resolved: bool) -> Result<(), ServerFnError> {
    let uid = uuid::Uuid::parse_str(&id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    let brief: uuid::Uuid = sqlx::query_scalar("select brief_id from draft_comments where id = $1")
        .bind(uid)
        .fetch_optional(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?
        .ok_or_else(|| ServerFnError::new("not found"))?;
    may_comment(&st.pool, brief).await?;
    sqlx::query("update draft_comments set resolved = $2 where id = $1")
        .bind(uid)
        .bind(resolved)
        .execute(&st.pool)
        .await
        .map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(())
}

/// Rewrites one passage by an instruction and returns only the passage, for
/// the editor to put in place of the selection.
#[server(RevisePassage, "/api")]
pub async fn revise_passage(draft_id: String, passage: String, instruction: String) -> Result<String, ServerFnError> {
    let uid = uuid::Uuid::parse_str(&draft_id).map_err(|_| ServerFnError::new("bad id"))?;
    let st = ssr::state()?;
    ssr::draft_access(&st.pool, uid, true).await?;
    if passage.trim().chars().count() < 3 || instruction.trim().is_empty() {
        return Err(ServerFnError::new("select a passage and say what should change"));
    }
    let brief_id = brief_of_draft(&st.pool, uid).await?;
    let brief = crate::draft_job::load_brief(&st.pool, brief_id).await.map_err(|e| ServerFnError::new(e.to_string()))?;
    let w = crate::writer::Writers::from_env().map_err(|e| ServerFnError::new(e.to_string()))?;
    let Some(w) = w.0 else { return Err(ServerFnError::new("no writing model is configured (OPENROUTER_API_KEY)")) };
    let instruction = format!(
        "{}\n\nThe text above is one passage of the article, not the whole of it. Return only the rewritten passage, in the same language, as plain text: no heading, no quotes, no comments before or after.",
        instruction.trim()
    );
    let out = w.revise(&brief, passage.trim(), &instruction).await.map_err(|e| ServerFnError::new(e.to_string()))?;
    Ok(out.trim().trim_matches('"').trim().to_string())
}

/// The editable article back to the markdown subset the app writes.
#[cfg(feature = "hydrate")]
fn to_markdown(root: &web_sys::Element) -> String {
    use wasm_bindgen::JsCast;
    fn inline(n: &web_sys::Node) -> String {
        let mut s = String::new();
        let kids = n.child_nodes();
        for i in 0..kids.length() {
            let Some(k) = kids.item(i) else { continue };
            match k.dyn_ref::<web_sys::Element>() {
                None => s.push_str(&k.text_content().unwrap_or_default().replace('\u{a0}', " ")),
                Some(e) => match e.tag_name().to_lowercase().as_str() {
                    "strong" | "b" => {
                        let t = inline(&k);
                        if !t.trim().is_empty() { s.push_str(&format!("**{}**", t.trim())); }
                    }
                    "br" => s.push(' '),
                    "code" => s.push_str(&format!("`{}`", k.text_content().unwrap_or_default())),
                    _ => s.push_str(&inline(&k)),
                },
            }
        }
        s
    }
    let mut out: Vec<String> = Vec::new();
    let kids = root.child_nodes();
    for i in 0..kids.length() {
        let Some(k) = kids.item(i) else { continue };
        let Some(e) = k.dyn_ref::<web_sys::Element>() else {
            let t = k.text_content().unwrap_or_default();
            if !t.trim().is_empty() { out.push(t.trim().to_string()); }
            continue;
        };
        let text = inline(&k).trim().to_string();
        match e.tag_name().to_lowercase().as_str() {
            "h1" => out.push(format!("# {text}")),
            "h2" => out.push(format!("## {text}")),
            "h3" | "h4" => out.push(format!("### {text}")),
            "ul" | "ol" => {
                let items = e.children();
                let mut l = Vec::new();
                for j in 0..items.length() {
                    if let Some(li) = items.item(j) {
                        let t = inline(&li).trim().to_string();
                        if !t.is_empty() { l.push(format!("- {t}")); }
                    }
                }
                if !l.is_empty() { out.push(l.join("\n")); }
            }
            _ if text.is_empty() => {}
            _ => out.push(text),
        }
    }
    out.join("\n\n")
}

#[cfg(feature = "hydrate")]
fn exec(cmd: &str, arg: &str) {
    use wasm_bindgen::JsCast;
    if let Some(d) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.dyn_into::<web_sys::HtmlDocument>().ok()) {
        let _ = d.exec_command_with_show_ui_and_value(cmd, false, arg);
    }
}

/// The selected text inside the editor, and the range to put a rewrite in.
#[cfg(feature = "hydrate")]
fn selection_in(root: &web_sys::Element) -> Option<(String, web_sys::Range)> {
    let sel = web_sys::window()?.get_selection().ok()??;
    if sel.range_count() == 0 { return None; }
    let r = sel.get_range_at(0).ok()?;
    let inside = r.common_ancestor_container().ok().is_some_and(|n| root.contains(Some(&n)));
    let t = sel.to_string().as_string().unwrap_or_default();
    (inside && !t.trim().is_empty()).then_some((t, r))
}

/// The draft as an editable article.
#[component]
pub(super) fn DraftEditor(text: RwSignal<Option<String>>, draft_id: String, on_close: Callback<bool>) -> impl IntoView {
    let save = ServerAction::<SaveDraft>::new();
    let draft_id = StoredValue::new(draft_id);
    let root = NodeRef::<leptos::html::Div>::new();
    let dirty = RwSignal::new(false);
    // the passage the toolbar acts on: rewrite or comment
    let picked = RwSignal::new(None::<String>);
    #[cfg(feature = "hydrate")]
    let range = StoredValue::new_local(None::<web_sys::Range>);
    let ask = RwSignal::new(None::<&'static str>);
    let note = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let msg = RwSignal::new(None::<Result<String, String>>);
    let initial = crate::markdown::to_html(&text.get_untracked().unwrap_or_default());

    let sync = move || {
        #[cfg(feature = "hydrate")]
        if let Some(r) = root.get_untracked() {
            text.set(Some(to_markdown(&r)));
        }
    };
    let grab = move |what: &'static str| {
        #[cfg(feature = "hydrate")]
        {
            let Some(r) = root.get_untracked() else { return };
            match selection_in(&r) {
                Some((t, rg)) => { picked.set(Some(t)); range.set_value(Some(rg)); ask.set(Some(what)); note.set(String::new()); msg.set(None); }
                None => msg.set(Some(Err("Select a passage in the article first.".into()))),
            }
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = what;
    };
    let fmt = move |cmd: &'static str, arg: &'static str| {
        #[cfg(feature = "hydrate")]
        { exec(cmd, arg); dirty.set(true); }
        #[cfg(not(feature = "hydrate"))]
        let _ = (cmd, arg);
    };
    let go = move |_: ()| {
        let Some(p) = picked.get_untracked() else { return };
        let n = note.get_untracked();
        busy.set(true);
        match ask.get_untracked() {
            Some("revise") => leptos::task::spawn_local(async move {
                match revise_passage(draft_id.get_value(), p, n).await {
                    Ok(new) => {
                        #[cfg(feature = "hydrate")]
                        if let (Some(rg), Some(doc)) = (range.get_value(), web_sys::window().and_then(|w| w.document())) {
                            let _ = rg.delete_contents();
                            let _ = rg.insert_node(&doc.create_text_node(&new));
                        }
                        #[cfg(not(feature = "hydrate"))]
                        let _ = new;
                        dirty.set(true);
                        ask.set(None);
                        msg.set(Some(Ok("Rewritten in place. Read it, then save.".into())));
                    }
                    Err(e) => msg.set(Some(Err(plain_error(&e)))),
                }
                busy.set(false);
            }),
            _ => leptos::task::spawn_local(async move {
                match add_comment(draft_id.get_value(), p, n).await {
                    Ok(()) => { ask.set(None); msg.set(Some(Ok("Comment added.".into()))); }
                    Err(e) => msg.set(Some(Err(plain_error(&e)))),
                }
                busy.set(false);
            }),
        }
    };
    Effect::new(move |_| {
        if let Some(Ok(_)) = save.value().get() {
            dirty.set(false);
        }
    });

    view! {
        <div class="ed">
            <div class="ed-tb" role="toolbar" aria-label="Formatting">
                <button type="button" title="Heading" on:mousedown=move |e| { e.prevent_default(); fmt("formatBlock", "h2"); }><b>"H2"</b></button>
                <button type="button" title="Subheading" on:mousedown=move |e| { e.prevent_default(); fmt("formatBlock", "h3"); }><b>"H3"</b></button>
                <button type="button" title="Paragraph" on:mousedown=move |e| { e.prevent_default(); fmt("formatBlock", "p"); }>"¶"</button>
                <button type="button" title="Bold" on:mousedown=move |e| { e.prevent_default(); fmt("bold", ""); }><b>"B"</b></button>
                <button type="button" title="List" on:mousedown=move |e| { e.prevent_default(); fmt("insertUnorderedList", ""); }>"• List"</button>
                <span class="ed-sep"></span>
                <button type="button" on:mousedown=move |e| { e.prevent_default(); grab("revise"); }>"Rewrite selection"</button>
                <button type="button" on:mousedown=move |e| { e.prevent_default(); grab("comment"); }>"Comment"</button>
                <span class="ed-state">{move || if save.pending().get() { "Saving…" } else if dirty.get() { "Unsaved changes" } else { "Saved" }}</span>
            </div>
            {move || ask.get().map(|what| view! {
                <div class="ed-ask">
                    <span class="ed-q">{format!("“{}”", picked.get().map(|p| p.chars().take(140).collect::<String>()).unwrap_or_default())}</span>
                    <input class="pt-filter" autofocus
                        placeholder=if what == "revise" { "What should change? e.g. shorter, add the 2025 figure, plainer" } else { "Your comment" }
                        prop:value=move || note.get() on:input=move |e| note.set(event_target_value(&e))
                        on:keydown=move |e| if e.key() == "Enter" { go(()); }/>
                    <button type="button" class="bf-btn bf-btn--primary" disabled=move || busy.get() || note.get().trim().is_empty() on:click=move |_| go(())>
                        {move || if busy.get() { "Working…" } else if what == "revise" { "Rewrite" } else { "Add comment" }}
                    </button>
                    <button type="button" class="bf-btn" on:click=move |_| ask.set(None)>"Cancel"</button>
                </div>
            })}
            {move || msg.get().map(|m| match m {
                Ok(t) => view! { <p class="cn-msg">{t}</p> }.into_any(),
                Err(e) => view! { <p class="error">{e}</p> }.into_any(),
            })}
            <div class="ed-body dv-text" contenteditable="true" spellcheck="true" node_ref=root inner_html=initial
                on:input=move |_| dirty.set(true)
                on:keydown=move |e| if (e.meta_key() || e.ctrl_key()) && e.key() == "s" {
                    e.prevent_default();
                    sync();
                    save.dispatch(SaveDraft { draft_id: draft_id.get_value(), content: text.get_untracked().unwrap_or_default() });
                }></div>
            <div class="ed-foot">
                <button type="button" class="bf-btn bf-btn--primary" disabled=move || save.pending().get() || !dirty.get()
                    on:click=move |_| { sync(); save.dispatch(SaveDraft { draft_id: draft_id.get_value(), content: text.get_untracked().unwrap_or_default() }); }>
                    "Save as a new version"
                </button>
                <button type="button" class="bf-btn" on:click=move |_| { sync(); on_close.run(save.value().get_untracked().is_some_and(|r| r.is_ok())); }>"Done"</button>
                <span class="bf-k">"⌘S saves. The original stays; each save adds a version."</span>
                {move || save.value().get().and_then(|r| r.err()).map(|e| view! { <span class="error">{plain_error(&e)}</span> })}
            </div>
        </div>
    }
}
