//! Publishing to other systems: WordPress through its REST API, and a
//! signed webhook for everything else. Secrets are sealed with
//! ChaCha20-Poly1305 under `MONOASK_SECRET_KEY` before they reach the
//! database, and opened only to make a request.

use anyhow::{anyhow, bail, Context};
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{ChaCha20Poly1305, Key, Nonce};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};

fn cipher() -> anyhow::Result<ChaCha20Poly1305> {
    let k = std::env::var("MONOASK_SECRET_KEY").map_err(|_| anyhow!("set MONOASK_SECRET_KEY (64 hex characters) to store connector secrets"))?;
    let bytes = hex::decode(k.trim()).context("MONOASK_SECRET_KEY must be hex")?;
    if bytes.len() != 32 {
        bail!("MONOASK_SECRET_KEY must be 32 bytes (64 hex characters)");
    }
    Ok(ChaCha20Poly1305::new(Key::from_slice(&bytes)))
}

/// Seals a secret as hex(nonce || ciphertext).
pub fn seal(plain: &str) -> anyhow::Result<String> {
    use rand::RngCore;
    let mut nonce = [0u8; 12];
    rand::thread_rng().fill_bytes(&mut nonce);
    let ct = cipher()?.encrypt(Nonce::from_slice(&nonce), plain.as_bytes()).map_err(|_| anyhow!("could not encrypt"))?;
    Ok(hex::encode([nonce.as_slice(), ct.as_slice()].concat()))
}

pub fn open(sealed: &str) -> anyhow::Result<String> {
    let raw = hex::decode(sealed).context("stored secret is damaged")?;
    if raw.len() < 13 {
        bail!("stored secret is damaged");
    }
    let (n, ct) = raw.split_at(12);
    let pt = cipher()?.decrypt(Nonce::from_slice(n), ct).map_err(|_| anyhow!("the stored secret does not open with this MONOASK_SECRET_KEY"))?;
    String::from_utf8(pt).context("stored secret is damaged")
}

/// HMAC-SHA256, hex, for signing webhook bodies.
pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> String {
    let mut k = [0u8; 64];
    if key.len() > 64 {
        k[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        k[..key.len()].copy_from_slice(key);
    }
    let (mut ipad, mut opad) = ([0x36u8; 64], [0x5cu8; 64]);
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let inner = Sha256::new().chain_update(ipad).chain_update(msg).finalize();
    hex::encode(Sha256::new().chain_update(opad).chain_update(inner).finalize())
}

/// What a publish produced.
pub struct Published {
    /// The public address, when the post is live
    pub url: Option<String>,
    /// The post's id in the CMS
    pub reference: Option<String>,
}

pub struct Post<'a> {
    pub title: &'a str,
    pub html: &'a str,
    pub markdown: &'a str,
    pub slug: &'a str,
    pub topic: &'a str,
    /// "draft", "publish" or "future"
    pub status: &'a str,
    /// RFC 3339, for "future"
    pub date: Option<String>,
    pub article_id: &'a str,
}

fn client() -> anyhow::Result<reqwest::Client> {
    Ok(reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build()?)
}

fn wp_base(site: &str) -> String {
    let s = site.trim().trim_end_matches('/');
    let s = if s.starts_with("http") { s.to_string() } else { format!("https://{s}") };
    format!("{s}/wp-json/wp/v2")
}

/// Who the application password signs in as: proof the connection works.
pub async fn wordpress_test(site: &str, user: &str, password: &str) -> anyhow::Result<String> {
    let r = client()?.get(format!("{}/users/me", wp_base(site))).basic_auth(user, Some(password)).send().await.context("could not reach the site")?;
    let code = r.status();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    if !code.is_success() {
        bail!("WordPress said {code}: {}", v.get("message").and_then(Value::as_str).unwrap_or("check the user and the application password"));
    }
    Ok(v.get("name").and_then(Value::as_str).unwrap_or(user).to_string())
}

pub async fn wordpress_publish(site: &str, user: &str, password: &str, post: &Post<'_>, update: Option<&str>) -> anyhow::Result<Published> {
    let mut body = json!({ "title": post.title, "content": post.html, "status": post.status, "slug": post.slug });
    if let Some(d) = &post.date {
        body["date_gmt"] = json!(d.trim_end_matches('Z'));
    }
    let url = match update {
        Some(id) => format!("{}/posts/{id}", wp_base(site)),
        None => format!("{}/posts", wp_base(site)),
    };
    let r = client()?.post(url).basic_auth(user, Some(password)).json(&body).send().await.context("could not reach the site")?;
    let code = r.status();
    let v: Value = r.json().await.unwrap_or(Value::Null);
    if !code.is_success() {
        bail!("WordPress said {code}: {}", v.get("message").and_then(Value::as_str).unwrap_or("the post was not saved"));
    }
    let live = v.get("status").and_then(Value::as_str) == Some("publish");
    Ok(Published {
        url: live.then(|| v.get("link").and_then(Value::as_str).map(String::from)).flatten(),
        reference: v.get("id").map(|i| i.to_string()),
    })
}

/// Sends the article as JSON, signed in `X-Monoask-Signature` (HMAC-SHA256
/// of the body). A reply with {"url": "..."} marks the article live there.
pub async fn webhook_send(endpoint: &str, secret: Option<&str>, payload: &Value) -> anyhow::Result<Published> {
    let body = serde_json::to_vec(payload)?;
    let mut req = client()?.post(endpoint.trim()).header("content-type", "application/json").header("user-agent", "monoask-webhook/1");
    if let Some(s) = secret.filter(|s| !s.is_empty()) {
        req = req.header("x-monoask-signature", format!("sha256={}", hmac_sha256(s.as_bytes(), &body)));
    }
    let r = req.body(body).send().await.context("could not reach the webhook")?;
    let code = r.status();
    if !code.is_success() {
        bail!("the webhook answered {code}");
    }
    let v: Value = r.json().await.unwrap_or(Value::Null);
    Ok(Published {
        url: v.get("url").and_then(Value::as_str).map(String::from),
        reference: v.get("id").map(|i| i.as_str().map(String::from).unwrap_or_else(|| i.to_string())),
    })
}

pub fn post_payload(post: &Post<'_>) -> Value {
    json!({
        "event": "article.publish",
        "article_id": post.article_id,
        "title": post.title,
        "topic": post.topic,
        "slug": post.slug,
        "status": post.status,
        "publish_at": post.date,
        "html": post.html,
        "markdown": post.markdown,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_matches_rfc4231_case_2() {
        assert_eq!(
            hmac_sha256(b"Jefe", b"what do ya want for nothing?"),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn sealed_secrets_open_and_differ() -> anyhow::Result<()> {
        std::env::set_var("MONOASK_SECRET_KEY", "11".repeat(32));
        let (a, b) = (seal("app pass word")?, seal("app pass word")?);
        assert_ne!(a, b);
        assert_eq!(open(&a)?, "app pass word");
        Ok(())
    }
}
