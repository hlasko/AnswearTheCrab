//! Light mode: an AnswerThePublic-style harvest at a fraction of the cost.
//!
//! The full autocomplete matrix fires ~58 requests per keyword. Light mode
//! sends, in parallel:
//!
//! * about a dozen `serp/google/autocomplete/live/advanced` probes with the
//!   strongest question, preposition and comparison modifiers,
//! * one `serp/google/organic/live/advanced` call, of which only the
//!   `people_also_ask` block is kept,
//! * one `dataforseo_labs/google/keyword_suggestions/live` call capped at
//!   [`LABS_LIMIT`] phrases, which brings volume and CPC.
//!
//! The 26-letter A-Z sweep is not part of the run; [`alphabet`] fetches it on
//! demand. The existing modes are untouched: this is a separate path.

use super::dataforseo::{location_code, DataForSeo};
use super::Probe;
use crate::domain::{classify_with, vocabulary, Category, Suggestion};
use futures::stream::{self, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;

/// Labs result cap in Light mode.
pub const LABS_LIMIT: usize = 150;

/// Question words probed in Light mode, per language. A short, strong list:
/// the rest of the vocabulary still classifies Labs phrases.
fn light_words(language: &str) -> (&'static [&'static str], &'static [&'static str], &'static [&'static str]) {
    match language.trim().to_lowercase().as_str() {
        "pl" => (
            &["jak", "czy", "dlaczego", "co", "gdzie", "kiedy", "ile", "który", "jaki"],
            &["dla", "bez", "na"],
            &["vs", "czy"],
        ),
        "de" => (
            &["wie", "was", "warum", "wann", "wo", "welche", "ist", "kann"],
            &["für", "mit", "ohne"],
            &["vs", "oder"],
        ),
        "es" => (
            &["cómo", "qué", "por qué", "cuándo", "dónde", "cuál", "cuánto", "es"],
            &["para", "con", "sin"],
            &["vs", "o"],
        ),
        "fr" => (
            &["comment", "quoi", "pourquoi", "quand", "où", "quel", "combien", "est"],
            &["pour", "avec", "sans"],
            &["vs", "ou"],
        ),
        _ => (
            &["how", "what", "why", "when", "where", "which", "can", "is", "does"],
            &["for", "with", "without"],
            &["vs", "or"],
        ),
    }
}

/// The Light probe set: question words before the seed, a few prepositions
/// and comparisons after it. About 12-15 queries, never the alphabet.
pub fn light_probes(keyword: &str, language: &str) -> Vec<Probe> {
    let kw = keyword.trim();
    let (questions, prepositions, comparisons) = light_words(language);
    let mut out = Vec::new();
    for w in questions {
        out.push(Probe {
            category: "questions",
            modifier: (*w).to_string(),
            query: format!("{w} {kw}"),
        });
    }
    for w in prepositions {
        out.push(Probe {
            category: "prepositions",
            modifier: (*w).to_string(),
            query: format!("{kw} {w}"),
        });
    }
    for w in comparisons {
        // "czy" also leads the question list; as a comparison it trails.
        out.push(Probe {
            category: "comparisons",
            modifier: (*w).to_string(),
            query: format!("{kw} {w}"),
        });
    }
    out
}

/// The A-Z probes, fetched only when the user asks.
pub fn alphabet_probes(keyword: &str) -> Vec<Probe> {
    let kw = keyword.trim();
    (b'a'..=b'z')
        .map(|c| {
            let l = (c as char).to_string();
            Probe {
                category: "alphabetical",
                modifier: l.clone(),
                query: format!("{kw} {l}"),
            }
        })
        .collect()
}

/// What a Light run produced.
#[derive(Debug, Default)]
pub struct LightHarvest {
    pub suggestions: Vec<Suggestion>,
    /// People Also Ask questions, in SERP order.
    pub paa: Vec<String>,
}

async fn run_probes(
    dfs: &DataForSeo,
    probes: Vec<Probe>,
    language: &str,
    location: i64,
) -> Vec<Suggestion> {
    let results: Vec<Vec<Suggestion>> = stream::iter(probes)
        .map(|p| {
            let dfs = dfs.clone();
            let language = language.to_string();
            async move {
                match dfs.autocomplete(&p.query, &language, location).await {
                    Ok(items) => items
                        .into_iter()
                        .map(|t| Suggestion::new(t, p.category, p.modifier.clone()))
                        .collect(),
                    Err(e) => {
                        tracing::warn!("light autocomplete failed for `{}`: {e}", p.query);
                        Vec::new()
                    }
                }
            }
        })
        .buffer_unordered(dfs.concurrency().max(1))
        .collect()
        .await;
    results.into_iter().flatten().collect()
}

/// People Also Ask questions for the seed. Only that block is read.
pub async fn people_also_ask(
    dfs: &DataForSeo,
    keyword: &str,
    language: &str,
    location: i64,
) -> anyhow::Result<Vec<String>> {
    let body = json!([{
        "keyword": keyword,
        "language_code": language,
        "location_code": location,
        "depth": 10,
        // Same trade as the brief's SERP call: depth 4 roughly quadruples
        // the questions for a fraction of a cent.
        "people_also_ask_click_depth": 4,
    }]);
    let value = dfs
        .post("/v3/serp/google/organic/live/advanced", body)
        .await?;
    Ok(parse_paa(&value))
}

/// Pulls question titles out of every `people_also_ask` item.
pub fn parse_paa(value: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in value
        .pointer("/tasks/0/result/0/items")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|i| i.get("type").and_then(Value::as_str) == Some("people_also_ask"))
    {
        for q in item
            .get("items")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            if let Some(t) = q.get("title").and_then(Value::as_str) {
                let t = t.trim().to_string();
                if !t.is_empty() && !out.iter().any(|x| x.eq_ignore_ascii_case(&t)) {
                    out.push(t);
                }
            }
        }
    }
    out
}

/// Turns PAA questions into wheel entries. They are questions by nature, so
/// one that names no known question word still lands in Questions, under
/// its own "PAA" spoke.
pub fn paa_suggestions(paa: &[String], keyword: &str, language: &str) -> Vec<Suggestion> {
    let vocab = vocabulary(language);
    paa.iter()
        .map(|q| {
            let text = q.trim_end_matches('?').trim().to_lowercase();
            let (cat, modifier) = classify_with(&text, keyword, vocab);
            let modifier = if cat == Category::Questions {
                modifier
            } else {
                "PAA".to_string()
            };
            Suggestion::new(text, "questions", modifier)
        })
        .collect()
}

/// Merges probe and PAA phrases with the Labs list. Probe categories win
/// (they say why the phrase was suggested); Labs metrics are copied onto any
/// phrase both returned; the remaining Labs phrases are appended.
pub fn merge(primary: Vec<Suggestion>, labs: Vec<Suggestion>) -> Vec<Suggestion> {
    let mut by_text: HashMap<String, Suggestion> = HashMap::new();
    for l in labs.iter() {
        by_text.insert(l.text.to_lowercase(), l.clone());
    }
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for mut s in primary {
        let key = s.text.trim().to_lowercase();
        if !seen.insert(key.clone()) {
            continue;
        }
        if let Some(l) = by_text.get(&key) {
            s.search_volume = l.search_volume;
            s.cpc = l.cpc;
            s.competition = l.competition;
            s.monthly = l.monthly.clone();
            s.trend_yearly = l.trend_yearly;
            s.trend_quarterly = l.trend_quarterly;
        }
        out.push(s);
    }
    for l in labs {
        if seen.insert(l.text.trim().to_lowercase()) {
            out.push(l);
        }
    }
    out
}

/// The whole Light run: probes, PAA and Labs in parallel.
pub async fn harvest(
    dfs: &DataForSeo,
    keyword: &str,
    language: &str,
    country: &str,
) -> anyhow::Result<LightHarvest> {
    let location = location_code(country);
    let labs_dfs = dfs.clone().with_limit(LABS_LIMIT);
    let (probed, paa, labs) = tokio::join!(
        run_probes(dfs, light_probes(keyword, language), language, location),
        people_also_ask(dfs, keyword, language, location),
        labs_dfs.keyword_suggestions(keyword, language, location),
    );
    let paa = paa.unwrap_or_else(|e| {
        tracing::warn!("light people also ask skipped: {e}");
        Vec::new()
    });
    let labs = labs.unwrap_or_else(|e| {
        tracing::warn!("light labs skipped: {e}");
        Vec::new()
    });
    let probed = super::dedupe(keyword, probed);
    if probed.is_empty() && paa.is_empty() && labs.is_empty() {
        anyhow::bail!("light mode: every DataForSEO call came back empty or failed");
    }
    let mut primary = probed;
    primary.extend(paa_suggestions(&paa, keyword, language));
    Ok(LightHarvest {
        suggestions: merge(primary, labs),
        paa,
    })
}

/// The on-demand A-Z sweep: 26 autocomplete probes.
pub async fn alphabet(
    dfs: &DataForSeo,
    keyword: &str,
    language: &str,
    country: &str,
) -> Vec<Suggestion> {
    let location = location_code(country);
    super::dedupe(
        keyword,
        run_probes(dfs, alphabet_probes(keyword), language, location).await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_probe_set_is_small_and_has_no_alphabet() {
        for lang in ["pl", "en", "de", "es", "fr"] {
            let ps = light_probes("x", lang);
            assert!((10..=15).contains(&ps.len()), "{lang}: {}", ps.len());
            assert!(ps.iter().all(|p| p.category != "alphabetical"));
        }
        let pl: Vec<String> = light_probes("pompa ciepła", "pl")
            .into_iter()
            .map(|p| p.query)
            .collect();
        assert!(pl.contains(&"jak pompa ciepła".to_string()));
        assert!(pl.contains(&"czy pompa ciepła".to_string()));
        assert_eq!(alphabet_probes("x").len(), 26);
    }

    #[test]
    fn paa_is_the_only_block_read() {
        let v = json!({"tasks":[{"result":[{"items":[
            {"type":"organic","title":"not me"},
            {"type":"people_also_ask","items":[{"title":"Jak działa pompa ciepła?"},{"title":"Czy pompa ciepła się opłaca?"}]}
        ]}]}]});
        assert_eq!(
            parse_paa(&v),
            ["Jak działa pompa ciepła?", "Czy pompa ciepła się opłaca?"]
        );
        let s = paa_suggestions(&parse_paa(&v), "pompa ciepła", "pl");
        assert!(s.iter().all(|x| x.category == "questions"));
        assert_eq!(s[0].modifier, "jak");
    }

    #[test]
    fn merge_keeps_probe_category_and_labs_metrics() {
        let mut l = Suggestion::new("jak działa pompa ciepła", "alphabetical", "d");
        l.search_volume = Some(900);
        let extra = Suggestion::new("pompa ciepła cena", "alphabetical", "c");
        let p = Suggestion::new("jak działa pompa ciepła", "questions", "jak");
        let m = merge(vec![p], vec![l, extra]);
        assert_eq!(m.len(), 2);
        assert_eq!(m[0].category, "questions");
        assert_eq!(m[0].search_volume, Some(900));
    }
}
