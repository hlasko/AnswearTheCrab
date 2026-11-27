//! Groups phrases into the topics they are really about.
//!
//! Seven hundred phrases about a keyword are not seven hundred topics. "kredyt
//! hipoteczny kalkulator", "kalkulator kredyt hipoteczny", "ing kredyt
//! hipoteczny kalkulator" and 85 others are one topic, and someone writing
//! about it wants one brief for the cluster, not one per variant.
//!
//! Measured on "kredyt hipoteczny" (699 phrases): grouping by the dominant
//! content stem puts 603 phrases into 92 clusters and leaves 96 alone. The
//! "kalkulator" cluster alone carries 88 phrases and 81K monthly searches,
//! which is the kind of thing a flat list hides.
//!
//! Local and free: stems and counts, no API. The stem length and stopword
//! list are shared with the gap detector, which needed the same tools.

use crate::domain::Suggestion;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// A topic and the phrases that belong to it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Cluster {
    /// The most searched phrase, standing in for the cluster's name.
    pub label: String,
    /// The stem the cluster was built on, for debugging and stable ids.
    pub stem: String,
    pub phrases: Vec<Suggestion>,
    /// Summed monthly volume across the phrases, when known.
    pub volume: i64,
    /// Median CPC across phrases that have one.
    pub cpc: Option<f64>,
    /// Summed monthly Bing volume, when the market has it.
    pub bing_volume: Option<i64>,
}

impl Cluster {
    pub fn len(&self) -> usize {
        self.phrases.len()
    }
    pub fn is_empty(&self) -> bool {
        self.phrases.is_empty()
    }
}

/// Function words that carry no topic, in the languages we handle.
const STOPWORDS: &[&str] = &[
    "jak", "co", "czy", "to", "jest", "sie", "się", "nie", "dla", "przy", "oraz", "lub", "ale",
    "tez", "też", "byc", "być", "ma", "na", "do", "od", "za", "po", "we", "ze", "że", "i", "a",
    "o", "u", "w", "z", "ktory", "który", "która", "które", "jego", "jej", "ich", "tym", "tej",
    "ten", "ta", "te", "tego", "sa", "są", "bez", "pod", "nad", "przed", "przez", "ile", "kiedy",
    "gdzie", "czym", "kto", "jaki", "jaka", "jakie", "jakim", "the", "and", "for", "with", "what",
    "how", "why", "when", "does", "can", "you", "your", "are", "is", "of", "to", "in", "on", "at",
    "it", "its", "this", "that", "an", "or", "but", "from", "about", "into", "than", "then",
    "they", "their", "where", "who", "which", "best", "vs",
];

/// Truncation length. Five characters: enough to merge Polish inflections
/// ("kalkulator"/"kalkulacja" both give "kalku") without merging unrelated
/// words as four would ("mielenie"/"mieszanie").
const STEM: usize = 5;

fn stems(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() > 2 && !STOPWORDS.contains(w))
        // A year is a qualifier, not a topic: "ranking 2025" and "ranking
        // 2026" are the ranking topic, not two year topics.
        .filter(|w| !(w.len() == 4 && w.starts_with("20") && w.chars().all(|c| c.is_ascii_digit())))
        .map(|w| w.chars().take(STEM).collect::<String>())
        .filter(|s| !STOPWORDS.contains(&s.as_str()))
        .collect()
}

/// Clusters phrases around the keyword they were harvested for.
///
/// The seed's own stems are removed first, since every phrase contains them
/// and they would put everything in one cluster. Each phrase then joins the
/// cluster of its most frequent remaining stem: the word most other phrases
/// share is the one most likely to name the topic. Phrases with nothing left
/// after the seed ("kredyt hipoteczny", "kredyt hipoteczny 2025") form the
/// seed's own cluster.
pub fn cluster(seed: &str, phrases: &[Suggestion]) -> Vec<Cluster> {
    let seed_stems: Vec<String> = stems(seed);

    let stemmed: Vec<(usize, Vec<String>)> = phrases
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let mut st = stems(&s.text);
            st.retain(|x| !seed_stems.contains(x));
            st.sort();
            st.dedup();
            (i, st)
        })
        .collect();

    // How many phrases each stem appears in: the signal for "what is this
    // group of phrases about".
    let mut freq: HashMap<&str, usize> = HashMap::new();
    for (_, st) in &stemmed {
        for s in st {
            *freq.entry(s.as_str()).or_default() += 1;
        }
    }

    let mut groups: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, st) in &stemmed {
        let key = st
            .iter()
            .max_by_key(|s| (freq[s.as_str()], std::cmp::Reverse(s.len())))
            .cloned()
            .unwrap_or_else(|| seed.to_lowercase());
        groups.entry(key).or_default().push(*i);
    }

    let mut out: Vec<Cluster> = groups
        .into_iter()
        .map(|(stem, idx)| {
            let mut members: Vec<Suggestion> = idx.iter().map(|&i| phrases[i].clone()).collect();
            members.sort_by_key(|s| std::cmp::Reverse(s.search_volume));
            let volume = nonnegative_total(members.iter().filter_map(|s| s.search_volume));
            let mut cpcs: Vec<f64> = members
                .iter()
                .filter_map(|s| s.cpc)
                .filter(|c| c.is_finite() && *c > 0.0)
                .collect();
            cpcs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            let cpc = cpcs.get(cpcs.len() / 2).copied();
            let bing_volume = if members.iter().any(|s| s.bing_volume.is_some()) {
                Some(nonnegative_total(
                    members.iter().filter_map(|s| s.bing_volume),
                ))
            } else {
                None
            };
            Cluster {
                label: members[0].text.clone(),
                stem,
                phrases: members,
                volume,
                cpc,
                bing_volume,
            }
        })
        .collect();

    // Biggest topics first: by volume where known, then by size, which is
    // what stands in for volume when a source does not carry it.
    out.sort_by_key(|c| std::cmp::Reverse((c.volume, c.len())));
    out
}

/// Provider counts cannot be negative. Cap totals rather than wrapping them.
pub(super) fn nonnegative_total(values: impl Iterator<Item = i64>) -> i64 {
    values.fold(0, |total, value| total.saturating_add(value.max(0)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(text: &str, vol: i64) -> Suggestion {
        Suggestion {
            text: text.into(),
            category: String::new(),
            modifier: String::new(),
            search_volume: Some(vol),
            cpc: None,
            competition: None,
            monthly: Vec::new(),
            trend_yearly: None,
            trend_quarterly: None,
            bing_volume: None,
            ai_volume: None,
            ai_monthly: Vec::new(),
        }
    }

    #[test]
    fn word_order_and_inflection_land_in_one_cluster() -> Result<(), &'static str> {
        // Real phrases: five spellings of the same topic.
        let phrases = vec![
            s("kredyt hipoteczny kalkulator", 40500),
            s("kalkulator kredyt hipoteczny", 12100),
            s("kalkulacja kredyt hipoteczny", 12100),
            s("kredyt kalkulator hipoteczny", 90),
            s("ing kredyt hipoteczny kalkulator", 1900),
            s("kredyt hipoteczny oprocentowanie", 1900),
        ];
        let c = cluster("kredyt hipoteczny", &phrases);
        let kalk = c
            .iter()
            .find(|c| c.stem == "kalku")
            .ok_or("a kalkulator cluster")?;
        assert_eq!(
            kalk.len(),
            5,
            "{:?}",
            kalk.phrases.iter().map(|p| &p.text).collect::<Vec<_>>()
        );
        assert_eq!(
            kalk.label, "kredyt hipoteczny kalkulator",
            "labelled by its most searched phrase"
        );
        assert_eq!(kalk.volume, 40500 + 12100 + 12100 + 90 + 1900);
        // The unrelated phrase stays out.
        assert!(!kalk
            .phrases
            .iter()
            .any(|p| p.text.contains("oprocentowanie")));
        Ok(())
    }

    #[test]
    fn counts_saturate_and_invalid_metrics_do_not_poison_clusters() -> Result<(), &'static str> {
        let mut phrases = vec![
            s("coffee", i64::MAX),
            s("coffee", i64::MAX),
            s("coffee", i64::MIN),
        ];
        for p in &mut phrases {
            p.bing_volume = p.search_volume;
        }
        phrases[0].cpc = Some(f64::INFINITY);
        phrases[1].cpc = Some(f64::NAN);
        phrases[2].cpc = Some(2.0);
        let groups = cluster("coffee", &phrases);
        let group = groups.first().ok_or("coffee cluster")?;
        assert_eq!(group.volume, i64::MAX);
        assert_eq!(group.bing_volume, Some(i64::MAX));
        assert_eq!(group.cpc, Some(2.0));
        assert_eq!(nonnegative_total([i64::MIN, 0].into_iter()), 0);
        assert!(cluster("coffee", &[]).is_empty());
        Ok(())
    }

    #[test]
    fn the_seed_alone_forms_its_own_cluster() -> Result<(), &'static str> {
        let phrases = vec![
            s("kredyt hipoteczny", 33100),
            s("kredyt hipoteczny 2025", 500),
            s("kredyt hipoteczny ing", 8100),
        ];
        let c = cluster("kredyt hipoteczny", &phrases);
        let seed = c
            .iter()
            .find(|c| c.stem == "kredyt hipoteczny")
            .ok_or("seed cluster")?;
        assert_eq!(seed.len(), 2, "bare seed and seed+year, not the ing one");
        Ok(())
    }

    #[test]
    fn a_brand_that_shares_a_word_with_the_topic_joins_the_more_common_stem(
    ) -> Result<(), &'static str> {
        // "ing kredyt hipoteczny kalkulator": both "ing" and "kalku" are
        // candidates. It should follow whichever is the bigger topic.
        let phrases = vec![
            s("kredyt hipoteczny kalkulator", 40500),
            s("kalkulator kredyt hipoteczny", 12100),
            s("pko kredyt hipoteczny kalkulator", 1900),
            s("ing kredyt hipoteczny kalkulator", 1900),
            s("ing kredyt hipoteczny", 8100),
        ];
        let c = cluster("kredyt hipoteczny", &phrases);
        let kalk = c
            .iter()
            .find(|c| c.stem == "kalku")
            .ok_or("kalkulator cluster")?;
        assert_eq!(
            kalk.len(),
            4,
            "kalkulator appears in 4 phrases, ing in 2, so the bank variants follow kalkulator"
        );
        Ok(())
    }

    #[test]
    fn biggest_topic_comes_first() {
        let phrases = vec![
            s("kredyt hipoteczny ranking", 4400),
            s("kredyt hipoteczny kalkulator", 40500),
            s("kalkulator kredyt hipoteczny", 12100),
        ];
        let c = cluster("kredyt hipoteczny", &phrases);
        assert_eq!(c[0].stem, "kalku");
    }
}

/// One proposed section of the article a topic needs: the phrases that share
/// a word beyond the topic's own, headed by the most searched of them.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Section {
    pub title: String,
    pub phrases: Vec<String>,
    pub volume: i64,
}

const QUESTION_WORDS: &[&str] = &[
    "jak", "czy", "ile", "co", "kiedy", "gdzie", "dlaczego", "jaki", "jaka", "jakie", "który", "która", "które", "po", "how",
    "what", "why", "when", "where", "which", "who", "can", "does", "is", "are", "should", "do",
];

/// Whether a phrase is asked as a question, by its category or first word.
pub fn is_question(p: &Suggestion) -> bool {
    p.category == "questions"
        || p.text
            .split_whitespace()
            .next()
            .is_some_and(|w| QUESTION_WORDS.contains(&w.to_lowercase().as_str()) && w.len() > 2)
}

/// A first outline for the topic's article: sections and an FAQ.
///
/// Questions go to the FAQ. Every other phrase joins the section of its most
/// shared word once the seed's and the topic's own words are set aside, the
/// same rule the topics themselves are built on, one level down. Local and
/// free; a writer's starting point, not an editor's.
pub fn outline(seed: &str, c: &Cluster) -> (Vec<Section>, Vec<String>) {
    // the seed's and the topic name's own words are in nearly every phrase
    let mut skip: Vec<String> = stems(seed);
    skip.push(c.stem.clone());
    skip.extend(stems(&c.label));
    let rest = |t: &str| -> Vec<String> { stems(t).into_iter().filter(|s| !skip.contains(s)).collect() };
    let mut faq: Vec<(String, i64)> = Vec::new();
    let mut plain: Vec<&Suggestion> = Vec::new();
    for p in &c.phrases {
        if is_question(p) {
            faq.push((p.text.clone(), p.search_volume.unwrap_or(0)));
        } else {
            plain.push(p);
        }
    }
    let mut freq: HashMap<String, usize> = HashMap::new();
    for p in &plain {
        let mut seen = rest(&p.text);
        seen.dedup();
        for s in seen {
            *freq.entry(s).or_default() += 1;
        }
    }
    let mut groups: BTreeMap<String, Vec<&Suggestion>> = BTreeMap::new();
    for p in plain {
        let key = rest(&p.text)
            .into_iter()
            .filter(|s| freq.get(s).copied().unwrap_or(0) > 1)
            .max_by_key(|s| freq.get(s).copied().unwrap_or(0))
            .unwrap_or_default();
        groups.entry(key).or_default().push(p);
    }
    let sections: Vec<Section> = groups
        .into_iter()
        .map(|(_, mut ps)| {
            ps.sort_by_key(|p| std::cmp::Reverse(p.search_volume.unwrap_or(0)));
            Section {
                title: ps.first().map(|p| p.text.clone()).unwrap_or_default(),
                volume: ps.iter().map(|p| p.search_volume.unwrap_or(0)).sum(),
                phrases: ps.iter().map(|p| p.text.clone()).collect(),
            }
        })
        .collect();
    // a lone phrase is a variant, not a section: fold those into one
    let (mut sections, lone): (Vec<Section>, Vec<Section>) = sections.into_iter().partition(|s| s.phrases.len() > 1 || s.title == c.label);
    sections.sort_by_key(|s| std::cmp::Reverse(s.volume));
    if !lone.is_empty() {
        sections.push(Section {
            title: "Other variants".into(),
            volume: lone.iter().map(|s| s.volume).sum(),
            phrases: lone.into_iter().flat_map(|s| s.phrases).collect(),
        });
    }
    // Six sections at most; the long tail folds into the last one.
    if sections.len() > 6 {
        let tail: Vec<Section> = sections.split_off(5);
        sections.push(Section {
            title: "Other variants".into(),
            volume: tail.iter().map(|s| s.volume).sum(),
            phrases: tail.into_iter().flat_map(|s| s.phrases).collect(),
        });
    }
    faq.sort_by_key(|q| std::cmp::Reverse(q.1));
    (sections, faq.into_iter().map(|q| q.0).collect())
}

/// What kind of page a topic calls for, from its words and its phrases.
pub fn page_kind(c: &Cluster) -> &'static str {
    const TOOL: &[&str] = &["kalkulator", "calculator", "symulator", "generator", "konwerter", "converter", "checker", "przelicznik", "tool", "narzędzie"];
    const CMP: &[&str] = &["ranking", "najlepsz", "porówn", "vs", "best", "top", "compare", "comparison", "versus", "najtańsz", "cheapest", "opinie", "reviews"];
    let words: Vec<String> = c.phrases.iter().take(20).flat_map(|p| p.text.to_lowercase().split_whitespace().map(String::from).collect::<Vec<_>>()).collect();
    let label = c.label.to_lowercase();
    if TOOL.iter().any(|t| label.contains(t)) {
        return "Tool";
    }
    let n = c.phrases.len().max(1);
    let cmp = c.phrases.iter().filter(|p| p.category == "comparisons" || CMP.iter().any(|w| p.text.to_lowercase().contains(w))).count();
    if CMP.iter().any(|w| label.contains(w)) || cmp * 3 > n {
        return "Comparison";
    }
    let q = c.phrases.iter().filter(|p| is_question(p)).count();
    if q * 3 > n || words.iter().any(|w| w == "jak" || w == "how") {
        return "Guide";
    }
    "Overview"
}

/// Phrases of a topic by kind: questions, comparisons, prepositions, other.
pub fn mix(c: &Cluster) -> [usize; 4] {
    let mut m = [0usize; 4];
    for p in &c.phrases {
        let i = if is_question(p) {
            0
        } else if p.category == "comparisons" {
            1
        } else if p.category == "prepositions" {
            2
        } else {
            3
        };
        m[i] += 1;
    }
    m
}

/// Twelve months of the topic's searches, summed over its phrases, and the
/// change over the year weighted by volume.
pub fn trend(c: &Cluster) -> (Vec<i64>, Option<i32>) {
    let mut months = vec![0i64; 12];
    let mut any = false;
    for p in &c.phrases {
        if p.monthly.len() == 12 {
            any = true;
            for (m, v) in months.iter_mut().zip(&p.monthly) {
                *m += v;
            }
        }
    }
    let (mut w, mut sum) = (0i64, 0f64);
    for p in &c.phrases {
        if let (Some(t), Some(v)) = (p.trend_yearly, p.search_volume) {
            w += v;
            sum += t as f64 * v as f64;
        }
    }
    let yoy = (w > 0).then(|| (sum / w as f64).round() as i32);
    (if any { months } else { Vec::new() }, yoy)
}
