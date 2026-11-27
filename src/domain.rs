use serde::{Deserialize, Serialize};

/// Categories mirroring AnswerThePublic's wheels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Category {
    Questions,
    Prepositions,
    Comparisons,
    Alphabetical,
    Related,
}

impl Category {
    pub fn as_str(&self) -> &'static str {
        match self {
            Category::Questions => "questions",
            Category::Prepositions => "prepositions",
            Category::Comparisons => "comparisons",
            Category::Alphabetical => "alphabetical",
            Category::Related => "related",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Category::Questions => "Questions",
            Category::Prepositions => "Prepositions",
            Category::Comparisons => "Comparisons",
            Category::Alphabetical => "Alphabeticals",
            Category::Related => "Related",
        }
    }

    pub fn all() -> [Category; 5] {
        [
            Category::Questions,
            Category::Prepositions,
            Category::Comparisons,
            Category::Alphabetical,
            Category::Related,
        ]
    }

    /// Inverse of [`Category::as_str`]; unknown values map to `Related`.
    pub fn parse(s: &str) -> Category {
        match s {
            "questions" => Category::Questions,
            "prepositions" => Category::Prepositions,
            "comparisons" => Category::Comparisons,
            "alphabetical" => Category::Alphabetical,
            _ => Category::Related,
        }
    }
}

pub const QUESTION_WORDS: [&str; 9] = [
    "how", "what", "why", "when", "where", "who", "which", "are", "can",
];

pub const PREPOSITIONS: [&str; 7] = ["for", "with", "without", "to", "near", "is", "can"];

pub const COMPARISONS: [&str; 6] = ["vs", "versus", "and", "or", "like", "compared to"];

/// Where suggestions are harvested from.
///
/// Each source is a different search box with its own audience: Google is
/// general web intent, YouTube is what people want to watch, Bing skews older
/// and more desktop, Amazon is purchase intent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Source {
    Google,
    YouTube,
    Bing,
    /// Perplexity's search box. What people ask an assistant, in their own
    /// words; no volume exists for it.
    Perplexity,
}

impl Source {
    pub fn as_str(&self) -> &'static str {
        match self {
            Source::Google => "google",
            Source::YouTube => "youtube",
            Source::Bing => "bing",
            Source::Perplexity => "perplexity",
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Source::Google => "Google",
            Source::YouTube => "YouTube",
            Source::Bing => "Bing",
            Source::Perplexity => "Perplexity",
        }
    }

    pub fn all() -> [Source; 4] {
        [
            Source::Google,
            Source::YouTube,
            Source::Bing,
            Source::Perplexity,
        ]
    }

    /// Unknown values fall back to Google, which is the default source.
    /// Use `str::parse::<Source>()` for new user input instead.
    pub fn parse(s: &str) -> Source {
        s.parse().unwrap_or(Source::Google)
    }
}

impl std::str::FromStr for Source {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "google" => Ok(Source::Google),
            "youtube" | "yt" => Ok(Source::YouTube),
            "bing" => Ok(Source::Bing),
            "perplexity" | "pplx" => Ok(Source::Perplexity),
            _ => Err("unknown source: expected google, youtube, bing, or perplexity"),
        }
    }
}

/// A searchable market: a country paired with a language the search engine
/// actually serves there.
///
/// DataForSEO rejects unsupported pairs outright ("Invalid Field:
/// 'language_code'"), and Poland for instance only offers `pl`. Offering the two
/// dropdowns independently let users build combinations that always fail, so the
/// UI presents valid markets instead.
pub struct Market {
    pub label: &'static str,
    pub language: &'static str,
    pub country: &'static str,
}

pub const MARKETS: [Market; 8] = [
    Market {
        label: "United States (English)",
        language: "en",
        country: "us",
    },
    Market {
        label: "United Kingdom (English)",
        language: "en",
        country: "gb",
    },
    Market {
        label: "Polska (polski)",
        language: "pl",
        country: "pl",
    },
    Market {
        label: "Deutschland (Deutsch)",
        language: "de",
        country: "de",
    },
    Market {
        label: "España (español)",
        language: "es",
        country: "es",
    },
    Market {
        label: "France (français)",
        language: "fr",
        country: "fr",
    },
    Market {
        label: "Canada (English)",
        language: "en",
        country: "ca",
    },
    Market {
        label: "Australia (English)",
        language: "en",
        country: "au",
    },
];

/// Looks up a market by its `"<language>-<country>"` key, defaulting to the
/// first entry when the key is empty.
pub fn market(key: &str) -> Option<&'static Market> {
    let key = key.trim().to_lowercase();
    if key.is_empty() {
        return MARKETS.first();
    }
    MARKETS
        .iter()
        .find(|m| format!("{}-{}", m.language, m.country) == key)
}

/// Modifier vocabulary for one language.
///
/// The probe matrix and the phrase classifier are only as good as these lists.
/// Running an English-only vocabulary over Polish results dumped every phrase
/// into "alphabetical", which is useless, so each supported language brings its
/// own words. Unknown languages fall back to English.
pub struct Vocabulary {
    pub questions: &'static [&'static str],
    pub prepositions: &'static [&'static str],
    pub comparisons: &'static [&'static str],
}

const EN: Vocabulary = Vocabulary {
    questions: &[
        "how", "what", "why", "when", "where", "who", "which", "are", "can", "is", "does", "do",
        "should", "will",
    ],
    prepositions: &[
        "for", "with", "without", "to", "near", "on", "in", "at", "from", "by",
    ],
    comparisons: &[
        "vs",
        "versus",
        "and",
        "or",
        "like",
        "compared to",
        "better than",
        "instead of",
    ],
};

const PL: Vocabulary = Vocabulary {
    questions: &[
        "jak", "jaki", "jaka", "jakie", "jakim", "co", "czy", "czym", "dlaczego", "kiedy", "gdzie",
        "kto", "ile", "który", "która", "które", "po co", "za ile",
    ],
    prepositions: &[
        "dla", "do", "z", "ze", "bez", "na", "w", "we", "od", "pod", "przy", "o",
    ],
    // "czy" mid-phrase is the Polish "X or Y" comparison ("kawa czy herbata"),
    // while a leading "czy" is a yes/no question and is caught earlier.
    comparisons: &[
        "vs",
        "czy",
        "albo",
        "lub",
        "zamiast",
        "porównanie",
        "lepszy niż",
    ],
};

const DE: Vocabulary = Vocabulary {
    questions: &[
        "wie", "was", "warum", "wann", "wo", "wer", "welche", "welcher", "ist", "sind", "kann",
    ],
    prepositions: &[
        "für", "mit", "ohne", "zu", "bei", "auf", "in", "von", "nach",
    ],
    comparisons: &[
        "vs",
        "oder",
        "und",
        "wie",
        "besser als",
        "statt",
        "vergleich",
    ],
};

const ES: Vocabulary = Vocabulary {
    questions: &[
        "como", "cómo", "que", "qué", "por que", "por qué", "cuando", "cuándo", "donde", "dónde",
        "quien", "quién", "cual", "cuál", "cuanto", "cuánto", "es",
    ],
    prepositions: &["para", "con", "sin", "de", "en", "por", "a", "desde"],
    comparisons: &[
        "vs",
        "o",
        "y",
        "como",
        "mejor que",
        "en lugar de",
        "comparacion",
    ],
};

const FR: Vocabulary = Vocabulary {
    questions: &[
        "comment", "quoi", "que", "pourquoi", "quand", "ou", "où", "qui", "quel", "quelle",
        "combien", "est",
    ],
    prepositions: &[
        "pour", "avec", "sans", "de", "en", "sur", "dans", "chez", "par",
    ],
    comparisons: &[
        "vs",
        "ou",
        "et",
        "comme",
        "mieux que",
        "au lieu de",
        "comparaison",
    ],
};

/// Vocabulary for a language code, falling back to English.
pub fn vocabulary(language: &str) -> &'static Vocabulary {
    match language.trim().to_lowercase().as_str() {
        "pl" => &PL,
        "de" => &DE,
        "es" => &ES,
        "fr" => &FR,
        _ => &EN,
    }
}

/// All vocabularies, for language detection.
const ALL_VOCABULARIES: [(&str, &Vocabulary); 5] = [
    ("en", &EN),
    ("pl", &PL),
    ("de", &DE),
    ("es", &ES),
    ("fr", &FR),
];

/// Counts how many phrases start with a question word from `vocab`.
fn leading_question_hits(phrases: &[String], vocab: &Vocabulary) -> usize {
    phrases
        .iter()
        .filter(|p| {
            let lower = p.to_lowercase();
            match lower.split_whitespace().next() {
                Some(first) => vocab.questions.contains(&first),
                None => false,
            }
        })
        .count()
}

/// Picks the vocabulary that best explains a batch of phrases.
///
/// The language dropdown is easy to leave on the wrong value: searching the
/// Polish phrase "kredyt hipoteczny" with the default `en` put 626 of 637
/// results into "alphabetical", because no Polish question word was recognised.
/// Rather than trusting the form, look at the phrases themselves and keep the
/// requested language only when nothing else explains them better.
pub fn detect_vocabulary(phrases: &[String], requested: &str) -> &'static Vocabulary {
    let requested_vocab = vocabulary(requested);
    let baseline = leading_question_hits(phrases, requested_vocab);

    let mut best = requested_vocab;
    let mut best_hits = baseline;
    for (_, vocab) in ALL_VOCABULARIES {
        let hits = leading_question_hits(phrases, vocab);
        // Require a clear margin so a couple of coincidental matches cannot
        // override an explicitly chosen language.
        if hits > best_hits * 2 && hits > 2 {
            best = vocab;
            best_hits = hits;
        }
    }
    best
}

/// Classifies a ready-made phrase into an ATP category.
///
/// Bulk endpoints (e.g. DataForSEO Labs) return finished long-tail phrases
/// rather than one response per modifier, so the category has to be derived
/// from the phrase itself. Checks run most-specific first: comparisons beat
/// prepositions, which beat questions, because "coffee vs tea for sleep"
/// is more usefully a comparison than a preposition.
pub fn classify(phrase: &str, seed: &str, language: &str) -> (Category, String) {
    classify_with(phrase, seed, vocabulary(language))
}

/// [`classify`] against an explicit vocabulary, so a batch can detect the
/// language once instead of per phrase.
pub fn classify_with(phrase: &str, seed: &str, vocab: &Vocabulary) -> (Category, String) {
    let lower = phrase.to_lowercase();
    let words: Vec<&str> = lower.split_whitespace().collect();

    // Modifier words that are part of the seed itself carry no signal: the seed
    // "ekspres do kawy" contains the preposition "do", so without this every
    // phrase would look like a preposition hit.
    let seed_lower = seed.trim().to_lowercase();
    let seed_words: Vec<&str> = seed_lower.split_whitespace().collect();
    let in_seed = |w: &str| {
        let parts: Vec<&str> = w.split(' ').collect();
        seed_words
            .windows(parts.len())
            .any(|win| win == parts.as_slice())
    };

    let has = |w: &str| {
        if in_seed(w) {
            return false;
        }
        let parts: Vec<&str> = w.split(' ').collect();
        words
            .windows(parts.len())
            .any(|win| win == parts.as_slice())
    };

    // A leading question word decides the phrase outright: "how to brew coffee"
    // is a question even though it also contains the preposition "to", and
    // "jak odkamienić ekspres" is a question despite containing "do".
    if let Some(first) = words.first() {
        if let Some(q) = vocab.questions.iter().find(|q| q == &first && !in_seed(q)) {
            return (Category::Questions, q.to_string());
        }
    }
    for c in vocab.comparisons {
        if has(c) {
            return (Category::Comparisons, c.to_string());
        }
    }
    for q in vocab.questions {
        if has(q) {
            return (Category::Questions, q.to_string());
        }
    }
    for p in vocab.prepositions {
        if has(p) {
            return (Category::Prepositions, p.to_string());
        }
    }

    // Alphabetical: bucket by the first character after the seed, mirroring the
    // "keyword + letter" probes. A phrase that is just the seed has no bucket.
    //
    // The prefix only counts when the seed ends on a word boundary: for the seed
    // "cold brew coffee", the phrase "cold brew coffeedesk" is the brand
    // Coffeedesk, not the seed followed by "desk", so it belongs under "c".
    let trimmed = lower.trim();
    let after_seed = trimmed.strip_prefix(&seed_lower).filter(|r| {
        r.is_empty() || r.starts_with(|c: char| c.is_whitespace() || c == '-' || c == ',')
    });
    let rest = match after_seed {
        Some(r) if r.trim().is_empty() => return (Category::Related, "related".to_string()),
        Some(r) => r.trim(),
        None if trimmed == seed_lower => return (Category::Related, "related".to_string()),
        None => trimmed,
    };
    match rest.chars().find(|c| c.is_alphanumeric()) {
        Some(c) => (Category::Alphabetical, c.to_lowercase().to_string()),
        None => (Category::Related, "related".to_string()),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Suggestion {
    pub text: String,
    pub category: String,
    pub modifier: String,
    /// Monthly search volume, only available from paid providers.
    pub search_volume: Option<i64>,
    /// Cost per click in USD, only available from paid providers.
    pub cpc: Option<f64>,
    /// Paid competition index 0-100, only available from paid providers.
    pub competition: Option<i32>,
    /// Twelve months of volume, oldest first, when the provider gives it.
    #[serde(default)]
    pub monthly: Vec<i64>,
    /// Change over the past year, in percent, when the provider gives it.
    #[serde(default)]
    pub trend_yearly: Option<i32>,
    /// Change over the past quarter, in percent.
    #[serde(default)]
    pub trend_quarterly: Option<i32>,
    /// Monthly searches on Bing, from Microsoft Advertising. Only for the
    /// six countries Bing publishes for; None elsewhere.
    #[serde(default)]
    pub bing_volume: Option<i64>,
    /// How often the phrase's words appear in questions, per DataForSEO's
    /// PAA-derived "AI search volume". Relative, not a count of AI queries.
    #[serde(default)]
    pub ai_volume: Option<i64>,
    /// Twelve months of the above, oldest first.
    #[serde(default)]
    pub ai_monthly: Vec<i64>,
}

impl Suggestion {
    pub fn new(
        text: impl Into<String>,
        category: impl Into<String>,
        modifier: impl Into<String>,
    ) -> Self {
        Self {
            text: text.into(),
            category: category.into(),
            modifier: modifier.into(),
            search_volume: None,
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

    /// Asked more than googled: the AI-question figure is at least 5% of
    /// Google's query volume.
    ///
    /// Calibrated twice. On seeds: "lokata" 284 vs 14.8K (1.9%) and "jak
    /// inwestować" 38 vs 590 (6.4%) ask, "obligacje skarbowe" 105 vs 165K
    /// (0.06%) googles. Then on a 699-phrase run, where a floor of 20 on the
    /// AI figure left one phrase: the long tail sits at 5-19, so the floor
    /// is 5, and the ratio rises to 5% because at 1.5% half the tail would
    /// qualify. What passes: "kredyt hipoteczny czy warto" 12 vs 50 (24%),
    /// "ile trzeba zarabiać żeby dostać kredyt hipoteczny" 13 vs 90 (14%),
    /// "w jakim banku kredyt hipoteczny" 10 vs 110 (9%). Questions, all.
    pub fn is_asked(&self) -> bool {
        match (self.ai_volume, self.search_volume) {
            (Some(a), Some(g)) if a >= 5 && g >= 50 => i128::from(a) * 100 >= i128::from(g) * 5,
            _ => false,
        }
    }

    /// Whether this phrase is the seed's words in another order. DataForSEO's
    /// AI figure counts questions containing all of a phrase's words in any
    /// order, so "hipoteczny kredyt" inherits every question about "kredyt
    /// hipoteczny" (231) while having 170 Google searches, and would top the
    /// asked list on a technicality.
    pub fn is_permutation_of(&self, seed: &str) -> bool {
        let mut a: Vec<String> = self
            .text
            .split_whitespace()
            .map(|w| w.to_lowercase())
            .collect();
        let mut b: Vec<String> = seed.split_whitespace().map(|w| w.to_lowercase()).collect();
        a.sort();
        b.sort();
        a == b
    }
}

/// Countries Bing publishes search volume for, as of a check on 2026-09-10
/// against DataForSEO's `keywords_data/bing/locations`: 20 537 locations,
/// six countries, no Poland. Anything else is rejected at the request, so
/// it is not worth sending.
pub fn bing_volume_available(language: &str, country: &str) -> bool {
    let c = country.to_lowercase();
    let l = language.to_lowercase();
    matches!(
        (l.as_str(), c.as_str()),
        ("en", "us" | "gb" | "uk" | "ca" | "au") | ("de", "de") | ("fr", "fr")
    )
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SearchSummary {
    pub id: String,
    pub provider: String,
    pub source: String,
    pub keyword: String,
    pub language: String,
    pub country: String,
    pub status: String,
    pub error: Option<String>,
    pub suggestion_count: i32,
    pub created_at: String,
    /// How old the run is, in words: "2 days ago".
    ///
    /// Computed on the server because the date library is a server-only
    /// dependency; shipping it to the browser to render one phrase would be a
    /// poor trade.
    pub age: String,
}

/// A phrase a competitor ranks for and the user's site does not.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GapPhrase {
    pub keyword: String,
    pub volume: Option<i64>,
    pub cpc: Option<f64>,
    pub competitor_rank: i32,
    /// The competitor's page that ranks, so the reader can see what beat them.
    pub competitor_url: String,
}

/// One keyword-gap comparison, stored.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GapRun {
    pub id: String,
    pub competitor: String,
    pub mine: String,
    pub language: String,
    pub country: String,
    pub phrases: Vec<GapPhrase>,
    /// How many phrases matched in total; `phrases` holds the top slice.
    pub total: i32,
    pub created_at: String,
}

/// A watched topic and its latest movement.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct WatchSummary {
    pub id: String,
    pub keyword: String,
    pub source: String,
    pub language: String,
    pub country: String,
    pub every_days: i32,
    pub enabled: bool,
    /// Newest finished search for this watch, for linking.
    pub latest_search: Option<String>,
    /// Added and removed since the run before, when both exist.
    pub added: i32,
    pub removed: i32,
    /// Age of the newest run, in words.
    pub age: String,
}

/// How hard a topic's current top 10 is to displace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Difficulty {
    /// Blogs and small sites. A good page can rank.
    Open,
    /// Mixed. Rankable with real depth and some authority.
    Contested,
    /// Banks, national portals, brands. Ranking needs more than content.
    Entrenched,
}

impl Difficulty {
    pub fn label(self) -> &'static str {
        match self {
            Self::Open => "Open",
            Self::Contested => "Contested",
            Self::Entrenched => "Entrenched",
        }
    }
    pub fn slug(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Contested => "contested",
            Self::Entrenched => "entrenched",
        }
    }
    pub fn advice(self) -> &'static str {
        match self {
            Self::Open => {
                "The pages that rank are blogs and small sites. A thorough page with real \
                 depth can take a place here."
            }
            Self::Contested => {
                "A mix of authorities. Rankable, but the page has to be clearly better than \
                 what is there, not just present."
            }
            Self::Entrenched => {
                "Banks, national portals or brands hold the top 10. Content alone rarely \
                 displaces them; aim for the AI answer and the long tail instead."
            }
        }
    }
}

/// A draft's claims checked against the pages that rank.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct DraftCheck {
    pub total: usize,
    pub backed: usize,
    /// Claims found in no source, for a human to verify before publishing.
    pub unbacked: Vec<UncheckedClaim>,
    /// How many sources the check ran against; zero means it could not run.
    pub sources: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct UncheckedClaim {
    pub text: String,
    /// "figure" or "attribution".
    pub kind: String,
}

/// The same keyword seen through different search engines.
///
/// Each engine's autosuggest reflects its own audience: a phrase all three
/// agree on has demand everywhere, while one only YouTube offers is a video
/// topic, and one only Bing offers tends to skew older and desktop-bound.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SourceOverlap {
    pub keyword: String,
    /// Sources that have a finished run for this keyword and market.
    pub sources: Vec<String>,
    /// Phrases every listed source suggests. The safest topics.
    pub shared: Vec<Suggestion>,
    /// Phrases only one source suggests, keyed by that source.
    pub only: Vec<(String, Vec<Suggestion>)>,
}

/// Autocomplete noise: a phrase with no measured searches that is either
/// not about the keyword at all ("które", "jakim") or only adds a letter,
/// a fragment of up to three letters or a code to it ("kawa h2", "q kawa",
/// "kawa er5", "kawa obi", "xtb kawa").
/// Engines produce these by completing single letters; they are not topics.
pub fn is_noise(seed: &str, s: &Suggestion) -> bool {
    if s.search_volume.unwrap_or(0) > 0 {
        return false;
    }
    // stems, so an inflected seed still counts: "kawa" matches "kawę", "kawy"
    let stems: Vec<String> = seed
        .to_lowercase()
        .split_whitespace()
        .map(|w| { let n = w.chars().count(); w.chars().take(if n > 3 { n - 1 } else { n }).collect() })
        .collect();
    let words: Vec<String> = s.text.to_lowercase().split_whitespace().map(String::from).collect();
    let is_seed = |w: &str| stems.iter().any(|k| w.starts_with(k.as_str()));
    if !words.iter().any(|w| is_seed(w)) {
        return true;
    }
    let rest: Vec<&String> = words.iter().filter(|w| !is_seed(w)).collect();
    !rest.is_empty() && rest.iter().all(|w| w.chars().count() <= 3 || w.chars().any(|c| c.is_ascii_digit()))
}

/// What the comparison across engines says, worked out from its lists.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct OverlapInsight {
    /// Real phrases (noise removed) in all the lists together
    pub phrases: usize,
    /// Of those, offered by every engine
    pub shared: usize,
    /// Measured monthly searches: all phrases, and the shared ones
    pub demand: i64,
    pub shared_demand: i64,
    /// Per engine: real phrases only it offers, and the noise dropped from them
    pub only: Vec<(String, usize, usize)>,
    pub noise: usize,
}

impl SourceOverlap {
    pub fn insight(&self) -> OverlapInsight {
        let real = |v: &[Suggestion]| v.iter().filter(|s| !is_noise(&self.keyword, s)).count();
        let vol = |v: &[Suggestion]| v.iter().filter_map(|s| s.search_volume).sum::<i64>();
        let shared = real(&self.shared);
        let only: Vec<(String, usize, usize)> = self.only.iter().map(|(k, v)| (k.clone(), real(v), v.len() - real(v))).collect();
        OverlapInsight {
            phrases: shared + only.iter().map(|o| o.1).sum::<usize>(),
            shared,
            demand: vol(&self.shared) + self.only.iter().map(|(_, v)| vol(v)).sum::<i64>(),
            shared_demand: vol(&self.shared),
            noise: self.shared.len() - shared + only.iter().map(|o| o.2).sum::<usize>(),
            only,
        }
    }
}

/// Difference between two runs of the same keyword and source.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchDiff {
    pub previous: SearchSummary,
    pub current: SearchSummary,
    /// Phrases present now but not in the earlier run.
    pub added: Vec<Suggestion>,
    /// Phrases that were there before and are gone now.
    pub removed: Vec<Suggestion>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SearchResult {
    pub search: SearchSummary,
    pub suggestions: Vec<Suggestion>,
}

/// Group suggestions by (category, modifier) preserving the canonical order.
/// A modifier (e.g. "how") together with its suggestions.
pub type ModifierGroup = (String, Vec<Suggestion>);
/// Suggestions grouped by category and then modifier.
pub type GroupedSuggestions = Vec<(Category, Vec<ModifierGroup>)>;

pub fn group(suggestions: &[Suggestion]) -> GroupedSuggestions {
    let mut out = Vec::new();
    for cat in Category::all() {
        let mut groups: Vec<ModifierGroup> = Vec::new();
        for s in suggestions.iter().filter(|s| s.category == cat.as_str()) {
            match groups.iter_mut().find(|(m, _)| *m == s.modifier) {
                Some((_, items)) => items.push(s.clone()),
                None => groups.push((s.modifier.clone(), vec![s.clone()])),
            }
        }
        groups.sort_by(|a, b| a.0.cmp(&b.0));
        if !groups.is_empty() {
            out.push((cat, groups));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cls(p: &str, seed: &str) -> (Category, String) {
        classify(p, seed, "en")
    }

    fn s(text: &str, cat: Category, m: &str) -> Suggestion {
        Suggestion::new(text, cat.as_str(), m)
    }

    #[test]
    fn groups_by_category_then_modifier() {
        let items = vec![
            s("how to brew coffee", Category::Questions, "how"),
            s("why coffee bitter", Category::Questions, "why"),
            s("how long coffee lasts", Category::Questions, "how"),
            s("coffee for sleep", Category::Prepositions, "for"),
        ];
        let g = group(&items);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].0, Category::Questions);
        // modifiers sorted alphabetically: how, why
        assert_eq!(g[0].1[0].0, "how");
        assert_eq!(g[0].1[0].1.len(), 2);
        assert_eq!(g[0].1[1].0, "why");
        assert_eq!(g[1].0, Category::Prepositions);
    }

    #[test]
    fn empty_categories_are_skipped() {
        assert!(group(&[]).is_empty());
    }

    #[test]
    fn classify_prefers_comparisons_then_prepositions_then_questions() {
        assert_eq!(cls("coffee vs tea", "coffee").0, Category::Comparisons);
        // comparison wins over the preposition "for"
        let (cat, m) = cls("coffee vs tea for sleep", "coffee");
        assert_eq!(cat, Category::Comparisons);
        assert_eq!(m, "vs");
        assert_eq!(cls("coffee for sleep", "coffee").0, Category::Prepositions);
        assert_eq!(cls("how to brew coffee", "coffee").0, Category::Questions);
    }

    #[test]
    fn classify_buckets_plain_phrases_alphabetically_after_the_seed() {
        let (cat, m) = cls("coffee grinder", "coffee");
        assert_eq!(cat, Category::Alphabetical);
        assert_eq!(m, "g");
        // seed not at the start still yields a stable bucket
        let (cat, m) = cls("best coffee beans", "coffee");
        assert_eq!(cat, Category::Alphabetical);
        assert_eq!(m, "b");
    }

    #[test]
    fn classify_matches_whole_words_not_substrings() {
        // "organic" contains "or", but must not count as a comparison
        assert_ne!(cls("organic coffee", "coffee").0, Category::Comparisons);
        // multi-word modifiers still match
        assert_eq!(cls("coffee compared to tea", "coffee").1, "compared to");
    }

    #[test]
    fn classify_requires_a_word_boundary_after_the_seed() {
        // Real result from Google for "cold brew coffee": Coffeedesk is a shop,
        // so the phrase is not the seed plus "desk" and must bucket under "c".
        let (cat, m) = cls("cold brew coffeedesk", "cold brew coffee");
        assert_eq!(cat, Category::Alphabetical);
        assert_eq!(m, "c");

        // A genuine suffix after a space still buckets on that word.
        assert_eq!(cls("cold brew coffee maker", "cold brew coffee").1, "m");
        // Hyphens count as a boundary too.
        assert_eq!(cls("cold brew coffee-maker", "cold brew coffee").1, "m");
    }

    #[test]
    fn classify_falls_back_to_related_for_the_bare_seed() {
        assert_eq!(cls("coffee", "coffee").0, Category::Related);
    }

    #[test]
    fn classify_understands_polish() {
        let seed = "ekspres do kawy";
        // Real phrases returned by DataForSEO for this seed. With an
        // English-only vocabulary all of these fell into "alphabetical".
        let q = classify("jak odkamienić ekspres do kawy", seed, "pl");
        assert_eq!(q.0, Category::Questions);
        assert_eq!(q.1, "jak");
        assert_eq!(
            classify("jaki ekspres do kawy do domu", seed, "pl").0,
            Category::Questions
        );
        assert_eq!(
            classify("ile kosztuje ekspres do kawy", seed, "pl").1,
            "ile"
        );

        // "dla" is a preposition, and must not be shadowed by the "do" in the seed.
        assert_eq!(
            classify("ekspres do kawy dla dzieci", seed, "pl").0,
            Category::Prepositions
        );

        // Mid-phrase "czy" is a comparison; leading "czy" is a question.
        assert_eq!(
            classify("kawa czy herbata", "kawa", "pl").0,
            Category::Comparisons
        );
        assert_eq!(
            classify("czy ekspres do kawy sie oplaca", seed, "pl").0,
            Category::Questions
        );

        // Plain product phrases still bucket alphabetically.
        assert_eq!(
            classify("ekspres do kawy philips", seed, "pl").0,
            Category::Alphabetical
        );
    }

    #[test]
    fn classify_falls_back_to_english_for_unknown_languages() {
        assert_eq!(
            classify("how to brew coffee", "coffee", "xx").0,
            Category::Questions
        );
    }

    #[test]
    fn detects_polish_phrases_despite_an_english_language_setting() {
        // Reproduces a real search: the keyword "kredyt hipoteczny" was sent with
        // the form still on "en", and 626 of 637 phrases fell into alphabetical.
        let phrases: Vec<String> = [
            "ile wkładu własnego na kredyt hipoteczny",
            "czy warto nadpłacać kredyt hipoteczny",
            "jaki kredyt hipoteczny",
            "jak się rozwieść mając kredyt hipoteczny",
            "ile trzeba zarabiać na kredyt hipoteczny",
            "kredyt hipoteczny kalkulator",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        let vocab = detect_vocabulary(&phrases, "en");
        let cats: Vec<Category> = phrases
            .iter()
            .map(|p| classify_with(p, "kredyt hipoteczny", vocab).0)
            .collect();

        assert_eq!(
            cats.iter().filter(|c| **c == Category::Questions).count(),
            5,
            "Polish question words should be recognised: {cats:?}"
        );
        assert_eq!(
            cats[5],
            Category::Alphabetical,
            "plain phrase stays alphabetical"
        );
    }

    #[test]
    fn detection_keeps_the_requested_language_for_matching_content() {
        let english: Vec<String> = [
            "how to brew coffee",
            "what is cold brew",
            "why coffee is bitter",
            "when to drink coffee",
            "coffee grinder",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();

        let vocab = detect_vocabulary(&english, "en");
        assert_eq!(
            classify_with("how to brew coffee", "coffee", vocab).0,
            Category::Questions
        );

        // A handful of ambiguous words must not hijack an explicit choice.
        let ambiguous: Vec<String> = ["a coffee", "o coffee", "coffee"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        let vocab = detect_vocabulary(&ambiguous, "en");
        assert_eq!(
            classify_with("how to brew coffee", "coffee", vocab).0,
            Category::Questions,
            "English vocabulary should survive a few stray matches"
        );
    }

    fn brief_with(pages: &[(usize, bool)], ai: bool) -> Brief {
        Brief {
            ai_answers: vec![],
            question_volumes: Default::default(),
            id: "x".into(),
            topic: "t".into(),
            language: "pl".into(),
            country: "pl".into(),
            status: "done".into(),
            error: None,
            ai_overview: ai.then(|| "answer".to_string()),
            ai_sources: vec![],
            questions: vec![],
            related: vec![],
            created_at: String::new(),
            competitors: pages
                .iter()
                .enumerate()
                .map(|(i, (n, faq))| Competitor {
                    rank: i as i32 + 1,
                    url: format!("https://e{i}.example"),
                    domain: format!("e{i}.example"),
                    title: None,
                    description: None,
                    parsed: true,
                    content: None,
                    domain_rank: None,
                    headings: (0..*n)
                        .map(|j| Heading {
                            level: 2,
                            title: if *faq && j + 1 == *n {
                                "Najczęstsze pytania".into()
                            } else {
                                format!("Sekcja {j}")
                            },
                        })
                        .collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn format_advice_reads_the_shape_of_ranking_pages() -> Result<(), &'static str> {
        // Numbers taken from a real brief: "jak odkamienić ekspres do kawy"
        // had 5 readable competitors, a median of 6 sections and 2 with a FAQ.
        let b = brief_with(
            &[(6, true), (18, true), (5, false), (10, false), (4, false)],
            true,
        );
        let a = b.format_advice().ok_or("format advice")?;
        assert_eq!(a.sample, 5);
        assert_eq!(
            a.sections, 6,
            "median, so the 18-heading outlier cannot skew it"
        );
        assert_eq!(a.with_faq, 2);
        assert!(
            a.headline.contains("FAQ"),
            "2 of 5 is enough to suggest one: {}",
            a.headline
        );
        assert!(
            a.detail.contains("Google already answers"),
            "AI overview must change the advice"
        );
        assert!(
            !a.detail.contains("  "),
            "no double spaces from line wrapping: {}",
            a.detail
        );
        Ok(())
    }

    #[test]
    fn format_advice_omits_faq_when_competitors_do_not_use_one() -> Result<(), &'static str> {
        // "ile kalorii ma latte": 7 readable, median 9, none with a FAQ.
        let b = brief_with(
            &[
                (9, false),
                (8, false),
                (10, false),
                (9, false),
                (7, false),
                (12, false),
                (9, false),
            ],
            false,
        );
        let a = b.format_advice().ok_or("format advice")?;
        assert_eq!(a.sections, 9);
        assert_eq!(a.with_faq, 0);
        assert!(!a.headline.contains("FAQ"));
        assert!(a.detail.contains("none use a FAQ"));
        assert!(!a.detail.contains("  "), "no double spaces: {}", a.detail);
        Ok(())
    }

    #[test]
    fn outline_filter_rejects_a_sidebar_of_unrelated_posts() {
        let h = |t: &str| Heading {
            level: 2,
            title: t.into(),
        };
        // Real extraction from zdrowie.pap.pl on the topic "czy kawa jest
        // zdrowa": one relevant heading, then the site's recent posts.
        let sidebar = vec![
            h("Czy picie kawy jest zdrowe? – Co jest faktem, a co mitem?"),
            h("Soja w chorobach tarczycy"),
            h("Skład i pora posiłków wpływają na późniejszy sen"),
            h("Grzyby chronią komórki?"),
            h("Mammografia a USG piersi"),
            h("zapisz się na newsletter"),
        ];
        assert!(!outline_looks_like_an_article(
            &sidebar,
            "czy kawa jest zdrowa"
        ));

        // Real extraction from dietetycy.org.pl on the same topic.
        let article = vec![
            h("Kawa źródłem polifenoli oraz kofeiny"),
            h("W której kawie znajdziemy najwięcej polifenoli?"),
            h("Ile kofeiny to za dużo?"),
            h("Kawa a choroby wątroby"),
            h("Kawa a układ sercowo-naczyniowy"),
            h("Podsumowanie"),
        ];
        assert!(outline_looks_like_an_article(
            &article,
            "czy kawa jest zdrowa"
        ));
    }

    #[test]
    fn prompt_asks_for_the_language_of_the_brief() {
        let mut b = brief_with(&[(6, false), (7, false), (8, false)], true);
        b.topic = "czy kawa jest zdrowa".into();
        b.language = "pl".into();
        let p = brief_prompt(&b);
        assert!(
            p.starts_with("Write an article in Polish"),
            "got: {}",
            &p[..60]
        );
        // The AI answer is context to go beyond, not text to restate.
        assert!(p.contains("Do not restate it"));
        // No keyword stuffing instructions.
        assert!(p.contains("No keyword repetition"));
    }

    #[test]
    fn faq_prompt_keeps_the_questions_and_asks_for_standalone_answers() {
        let mut b = brief_with(&[(6, false), (7, false)], true);
        b.topic = "ile kalorii ma latte".into();
        b.language = "pl".into();
        b.questions = vec![
            "Ile kalorii ma latte na mleku owsianym?".into(),
            "Czy latte tuczy?".into(),
        ];
        let p = faq_prompt(&b);

        assert!(
            p.starts_with("Write a FAQ section in Polish"),
            "got: {}",
            &p[..40]
        );
        // The questions are the headings; losing one loses a heading.
        for q in &b.questions {
            assert!(p.contains(q.as_str()), "missing question: {q}");
        }
        assert!(p.contains("wording intact"));
        // These answers get quoted away from the page they live on.
        assert!(p.contains("make sense on its own"));
        // A FAQ is answers, not an essay with an intro.
        assert!(p.contains("No introduction"));
        // The article instructions must not leak in.
        assert!(
            !p.contains("Ground the ranking pages cover"),
            "article section leaked in"
        );
    }

    #[test]
    fn faq_markers_cover_the_spellings_pages_actually_use() {
        let faq_heading = |title: &str| {
            let t = title.to_lowercase();
            FAQ_MARKERS.iter().any(|m| t.contains(m))
        };
        // Headings taken verbatim from competitors in the database.
        for h in [
            "FAQ – najczęściej zadawane pytania",
            "FAQ - pytania i odpowiedzi",
            "FAQ",
            "Najczęstsze pytania",
        ] {
            assert!(faq_heading(h), "should detect: {h}");
        }
        // Very common in Polish and shares no substring with "najczęstsze
        // pytania", so it needs its own marker rather than relying on "FAQ".
        assert!(faq_heading("Najczęściej zadawane pytania"));
        assert!(faq_heading("Häufig gestellte Fragen"));
        // Ordinary sections must not be mistaken for a FAQ.
        for h in ["Podsumowanie", "Bibliografia", "Ile kofeiny to za dużo?"] {
            assert!(!faq_heading(h), "should not detect: {h}");
        }
    }

    #[test]
    fn format_advice_needs_enough_readable_competitors() {
        // Parsing fails for about 40% of pages, so a brief can end up with too
        // little to say anything honest. Silence beats a guess from one page.
        assert!(brief_with(&[(6, true), (5, false)], true)
            .format_advice()
            .is_none());
        assert!(brief_with(&[(6, true), (5, false), (7, false)], true)
            .format_advice()
            .is_some());
    }

    #[test]
    fn very_short_competitors_mean_it_is_not_an_article() -> Result<(), &'static str> {
        // "zielona kawa gdzie kupić" had a median of 4; a listing page rather
        // than a guide. Two or fewer sections is not an article at all.
        let b = brief_with(&[(1, false), (2, false), (2, false), (0, false)], false);
        let a = b.format_advice().ok_or("format advice")?;
        assert!(a.headline.contains("Short page"), "got: {}", a.headline);
        Ok(())
    }

    #[test]
    fn sources_round_trip_and_default_to_google() {
        for s in Source::all() {
            assert_eq!(Source::parse(s.as_str()), s);
        }
        // Rows written before multi-source support, and any unknown value,
        // must read back as Google rather than failing.
        assert_eq!(Source::parse(""), Source::Google);
        assert_eq!(Source::parse("nonsense"), Source::Google);
        assert_eq!(Source::parse("YouTube"), Source::YouTube);
        assert_eq!(Source::parse("yt"), Source::YouTube);
    }

    #[test]
    fn strict_sources_round_trip_and_reject_unknown_input() {
        for source in Source::all() {
            assert_eq!(source.as_str().parse::<Source>(), Ok(source));
            assert_eq!(source.label().parse::<Source>(), Ok(source));
        }
        assert_eq!(" YT ".parse::<Source>(), Ok(Source::YouTube));
        assert_eq!(" PPLX ".parse::<Source>(), Ok(Source::Perplexity));
        assert_eq!(" GOOGLE ".parse::<Source>(), Ok(Source::Google));
        for invalid in ["", " ", "\n\t", "nonsense", "googl", "google,bing"] {
            assert!(invalid.parse::<Source>().is_err(), "accepted {invalid:?}");
            assert_eq!(Source::parse(invalid), Source::Google);
        }
    }

    #[test]
    fn markets_are_valid_and_looked_up_by_key() {
        assert_eq!(market("pl-pl").map(|m| m.language), Some("pl"));
        assert_eq!(market("EN-GB").map(|m| m.country), Some("gb"));
        // Empty falls back to the first market rather than erroring.
        assert!(market("").is_some());
        // A pair the search engine does not serve is not offered at all.
        assert!(market("en-pl").is_none());
        assert!(market("nonsense").is_none());

        // Every market must map to a vocabulary we actually have, otherwise
        // classification silently degrades to English.
        for m in MARKETS.iter() {
            let v = vocabulary(m.language);
            assert!(
                !v.questions.is_empty(),
                "no vocabulary for market {}",
                m.label
            );
        }
    }

    #[test]
    fn category_roundtrip() {
        for c in Category::all() {
            assert_eq!(Category::parse(c.as_str()), c);
        }
    }
}

// ---------------------------------------------------------------------------
// Content Writer
// ---------------------------------------------------------------------------

/// A page competing for a topic, with whatever structure we managed to read.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Competitor {
    pub rank: i32,
    pub url: String,
    pub domain: String,
    pub title: Option<String>,
    pub description: Option<String>,
    /// `(level, title)` pairs, e.g. `(2, "Why descaling matters")`.
    ///
    /// Empty when the page could not be parsed. Measured success rate is about
    /// 61%, so a brief has to stay useful without this.
    pub headings: Vec<Heading>,
    pub parsed: bool,
    /// Body text of the page, when parsing succeeded. Used to check a
    /// draft's figures and claims against what already ranks.
    #[serde(default)]
    pub content: Option<String>,
    /// Domain authority, 0-1000. How hard this page is to displace.
    #[serde(default)]
    pub domain_rank: Option<i32>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Heading {
    pub level: i32,
    pub title: String,
}

/// Everything gathered about one topic, independent of where it came from.
///
/// This is the seam that keeps the architecture open: research sources fill this
/// in, and the UI and exports only ever read it. Adding AEO/GEO later means
/// adding a source that contributes to these fields, not reshaping the type.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Brief {
    pub id: String,
    pub topic: String,
    pub language: String,
    pub country: String,
    pub status: String,
    pub error: Option<String>,
    /// Google's AI answer, absent for roughly half of topics.
    pub ai_overview: Option<String>,
    /// Domains cited by that answer: the concrete target list for AEO work.
    pub ai_sources: Vec<String>,
    /// "People also ask" entries, usable as FAQ headings verbatim.
    pub questions: Vec<String>,
    pub related: Vec<String>,
    pub competitors: Vec<Competitor>,
    /// What an answer engine already replies to this topic's questions, and
    /// which sites it cites. Empty when the topic was never asked.
    #[serde(default)]
    pub ai_answers: Vec<AiAnswer>,
    /// Volumes per question, when measured. See [`QuestionVolume`].
    #[serde(default)]
    pub question_volumes: std::collections::HashMap<String, QuestionVolume>,
    pub created_at: String,
}

/// One section of a suggested outline, with why it is there.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineSection {
    pub title: String,
    /// The measured reason, e.g. "Most asked: 216 AI asks a month".
    pub note: String,
    pub ai: Option<i64>,
    /// True when the section comes from ground the AI answer leaves out.
    pub gap: bool,
}

/// A suggested outline built only from what the brief measured: questions
/// people ask often enough become sections, subjects the ranking pages cover
/// and Google's AI answer skips are added after them, the rest is the FAQ.
/// Nothing here is invented; every line points at a number in the brief.
#[derive(Debug, Clone, PartialEq)]
pub struct Outline {
    pub h1: String,
    pub sections: Vec<OutlineSection>,
    pub faq: Vec<(String, Option<i64>)>,
}

impl Brief {
    pub fn outline(&self) -> Outline {
        let qs = self.questions_by_volume();
        let top = qs.first().and_then(|(_, v)| v.ai).unwrap_or(0);
        let mut sections: Vec<OutlineSection> = Vec::new();
        let mut faq = Vec::new();
        for (q, v) in qs {
            // A section needs real demand: at least 5% of the most asked
            // question, and no more than five of them so the page stays one page.
            let big = v.ai.is_some_and(|n| n > 0 && n * 20 >= top) && sections.len() < 5;
            match (big, v.ai) {
                (true, Some(n)) => {
                    let mut note = if sections.is_empty() {
                        format!("Most asked: {n} AI asks a month")
                    } else {
                        format!("{n} AI asks a month")
                    };
                    if let Some(g) = v.google {
                        note.push_str(&format!(", {g} Google searches"));
                    }
                    sections.push(OutlineSection { title: q, note, ai: v.ai, gap: false });
                }
                _ => faq.push((q, v.ai)),
            }
        }
        for g in crate::aeo::topic_gap(self).into_iter().take(3) {
            sections.push(OutlineSection {
                note: format!("On {} ranking pages, missing from Google's AI answer", g.competitors),
                title: g.title,
                ai: None,
                gap: true,
            });
        }
        let mut h1 = self.topic.trim().to_string();
        if let Some(first) = h1.chars().next() {
            h1 = first.to_uppercase().collect::<String>() + &h1[first.len_utf8()..];
        }
        Outline { h1, sections, faq }
    }
}

/// How much demand a People Also Ask question has.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct QuestionVolume {
    /// Monthly Google searches, when Google knows the phrase (rare for full
    /// questions: 1 of 15 in the first measured brief).
    pub google: Option<i64>,
    /// DataForSEO's AI search volume: how often the question is put to AI
    /// assistants. Known for nearly every question.
    pub ai: Option<i64>,
}

/// The phrase a volume lookup expects: lowercase, no question mark.
pub fn volume_key(q: &str) -> String {
    q.trim()
        .trim_end_matches(['?', '!', '.'])
        .trim()
        .to_lowercase()
}

impl Brief {
    /// Questions with their volumes, highest first: AI volume, then Google,
    /// then the original order for unmeasured ones.
    pub fn questions_by_volume(&self) -> Vec<(String, QuestionVolume)> {
        let mut out: Vec<(usize, String, QuestionVolume)> = self
            .questions
            .iter()
            .enumerate()
            .map(|(i, q)| {
                let v = self
                    .question_volumes
                    .get(&volume_key(q))
                    .cloned()
                    .unwrap_or_default();
                (i, q.clone(), v)
            })
            .collect();
        out.sort_by(|a, b| {
            b.2.ai
                .unwrap_or(-1)
                .cmp(&a.2.ai.unwrap_or(-1))
                .then(b.2.google.unwrap_or(-1).cmp(&a.2.google.unwrap_or(-1)))
                .then(a.0.cmp(&b.0))
        });
        out.into_iter().map(|(_, q, v)| (q, v)).collect()
    }
}

/// An AI reading of one section, with the facts it was given.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SectionSummary {
    pub kind: String,
    pub summary: String,
    /// Exactly what the model was shown. Kept so the reading can be checked
    /// against the data rather than trusted.
    pub facts: String,
    pub model: String,
    pub created_at: String,
}

/// One question put to an answer engine, and who it cited.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AiAnswer {
    pub question: String,
    pub answer: String,
    /// Cited domains in the order the answer cites them.
    pub domains: Vec<String>,
    pub urls: Vec<String>,
    pub cited: bool,
    pub cited_rank: Option<i32>,
}

/// A set of questions put to an answer engine at one time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AiAnswerRun {
    pub id: String,
    pub topic: String,
    pub language: String,
    pub country: String,
    pub domain: String,
    pub model: String,
    pub answers: Vec<AiAnswer>,
    pub created_at: String,
}

impl AiAnswerRun {
    /// How many of the questions cited the watched domain.
    pub fn hits(&self) -> usize {
        self.answers.iter().filter(|a| a.cited).count()
    }

    /// Domains by how many of these questions they are cited in, most first.
    /// This is the leaderboard: who the assistant treats as the source on
    /// this topic.
    pub fn leaderboard(&self) -> Vec<(String, usize)> {
        use std::collections::HashMap;
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for a in &self.answers {
            // A domain cited three times in one answer is still one question.
            let mut seen: Vec<&str> = Vec::new();
            for d in &a.domains {
                if !seen.contains(&d.as_str()) {
                    seen.push(d);
                    *counts.entry(d).or_default() += 1;
                }
            }
        }
        let mut v: Vec<(String, usize)> = counts
            .into_iter()
            .map(|(d, n)| (d.to_string(), n))
            .collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }

    /// Questions the topic's regulars answer least.
    ///
    /// A "regular" is a domain cited in at least half the answers. The
    /// first live run showed why the first rule (no domain cited three
    /// times) was useless: lendi.pl and rankomat.pl appear in 20 of 20
    /// answers, so every question looked owned and the list was empty.
    /// What is actionable is the relative one: the questions where the
    /// fewest regulars show up have the thinnest incumbent coverage.
    pub fn open_questions(&self) -> Vec<&AiAnswer> {
        let half = self.answers.len().div_ceil(2).max(2);
        let regulars: Vec<String> = self
            .leaderboard()
            .into_iter()
            .filter(|(_, n)| *n >= half)
            .map(|(d, _)| d)
            .collect();
        if regulars.is_empty() {
            return self.answers.iter().collect();
        }
        let count = |a: &AiAnswer| a.domains.iter().filter(|d| regulars.contains(d)).count();
        let fewest = self.answers.iter().map(count).min().unwrap_or(0);
        // Only worth calling open when the regulars are actually thinner
        // here than everywhere else.
        let most = self.answers.iter().map(count).max().unwrap_or(0);
        if fewest == most {
            return Vec::new();
        }
        let mut v: Vec<&AiAnswer> = self.answers.iter().filter(|a| count(a) <= fewest).collect();
        v.sort_by_key(|a| a.question.len());
        v
    }

    /// How many regulars the average answer cites, for the copy to explain
    /// what "fewest" means.
    pub fn regulars(&self) -> Vec<String> {
        let half = self.answers.len().div_ceil(2).max(2);
        self.leaderboard()
            .into_iter()
            .filter(|(_, n)| *n >= half)
            .map(|(d, _)| d)
            .collect()
    }
}

#[cfg(test)]
mod ai_answer_tests {
    use super::{AiAnswer, AiAnswerRun};

    fn run(rows: &[(&str, &[&str])]) -> AiAnswerRun {
        AiAnswerRun {
            id: String::new(),
            topic: String::new(),
            language: "pl".into(),
            country: "pl".into(),
            domain: "mine.pl".into(),
            model: "sonar".into(),
            created_at: String::new(),
            answers: rows
                .iter()
                .map(|(q, ds)| AiAnswer {
                    question: (*q).to_string(),
                    answer: String::new(),
                    domains: ds.iter().map(|d| d.to_string()).collect(),
                    urls: vec![],
                    cited: ds.contains(&"mine.pl"),
                    cited_rank: ds
                        .iter()
                        .position(|d| *d == "mine.pl")
                        .map(|i| i as i32 + 1),
                })
                .collect(),
        }
    }

    #[test]
    fn the_leaderboard_counts_questions_not_citations() {
        let r = run(&[
            ("a", &["x.pl", "x.pl", "y.pl"]),
            ("b", &["x.pl"]),
            ("c", &["y.pl"]),
        ]);
        assert_eq!(
            r.leaderboard(),
            vec![("x.pl".to_string(), 2), ("y.pl".to_string(), 2)]
        );
    }

    #[test]
    fn open_questions_are_the_ones_the_regulars_answer_least() {
        // x.pl is in every answer but one; that one is the opening.
        let r = run(&[
            ("a", &["x.pl", "y.pl"]),
            ("b", &["x.pl"]),
            ("c", &["z.pl"]),
            ("d", &["x.pl"]),
        ]);
        let open: Vec<&str> = r
            .open_questions()
            .iter()
            .map(|a| a.question.as_str())
            .collect();
        assert_eq!(open, vec!["c"]);
    }

    #[test]
    fn nothing_is_open_when_the_regulars_are_everywhere() {
        let r = run(&[("a", &["x.pl"]), ("b", &["x.pl"]), ("c", &["x.pl"])]);
        assert!(r.open_questions().is_empty());
    }

    #[test]
    fn hits_counts_the_watched_domain() {
        let r = run(&[("a", &["mine.pl"]), ("b", &["x.pl"])]);
        assert_eq!(r.hits(), 1);
    }
}

/// Where a tracked page stands for one phrase.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PhraseRank {
    pub phrase: String,
    /// Organic position, 1-based. None when the page is not in the top 100.
    pub rank: Option<i32>,
}

/// One check of a tracked page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct PageCheck {
    pub best_rank: Option<i32>,
    pub ranks: Vec<PhraseRank>,
    pub cited: Option<bool>,
    pub checked_at: String,
    /// The calendar day, "Oct 27", for a time axis
    #[serde(default)]
    pub day: String,
}

/// A published page, and how it has fared since.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrackedPage {
    pub id: String,
    pub url: String,
    pub topic: String,
    pub language: String,
    pub country: String,
    pub phrases: Vec<String>,
    pub enabled: bool,
    /// Newest first.
    pub checks: Vec<PageCheck>,
    pub created_at: String,
}

impl TrackedPage {
    pub fn latest(&self) -> Option<&PageCheck> {
        self.checks.first()
    }

    /// Change in best rank against the previous check. Negative is better,
    /// because rank 3 beats rank 8.
    pub fn movement(&self) -> Option<i32> {
        let now = self.latest()?.best_rank?;
        let before = self.checks.get(1)?.best_rank?;
        now.checked_sub(before)
    }

    /// A sentence a person can act on, rather than a table of numbers.
    pub fn verdict(&self) -> String {
        let Some(last) = self.latest() else {
            return "Not checked yet.".into();
        };
        let cited = matches!(last.cited, Some(true));
        // "Yet" is only true for a page that never ranked; one that fell out
        // of the top 100 needs saying so.
        let was_ranked = self.checks.iter().skip(1).any(|c| c.best_rank.is_some());
        match (last.best_rank, cited) {
            (None, true) if was_ranked => "Dropped out of the top 100, but the assistant still cites it.".into(),
            (None, false) if was_ranked => "Dropped out of the top 100 for every tracked phrase.".into(),
            (None, true) => "Not in the top 100 yet, but the assistant already cites it.".into(),
            (None, false) => "Not in the top 100 for any tracked phrase yet.".into(),
            (Some(r), true) if r <= 10 => {
                format!("On page one (best position {r}) and cited by the assistant.")
            }
            (Some(r), false) if r <= 10 => format!(
                "On page one (best position {r}) but the assistant does not cite it. This is the AEO gap: found, not quoted."
            ),
            (Some(r), true) => format!("Position {r}, and cited by the assistant despite that."),
            (Some(r), false) => format!("Position {r}. Ranking comes first here."),
        }
    }
}

/// One recorded citation check, for showing change over time.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct CitationRecord {
    pub domain: String,
    pub topic: String,
    pub cited: bool,
    pub citation_rank: Option<i32>,
    pub organic_rank: Option<i32>,
    /// Times the brand is named in the AI answer text.
    #[serde(default)]
    pub mentions: i32,
    pub created_at: String,
}

/// What the pages that already rank suggest you should write.
///
/// Derived from competitor structure rather than guessed: the brief already
/// knows how many sections ranking pages use and whether they close with a FAQ,
/// so it can say "article, ~7 sections, with a FAQ" instead of leaving the
/// reader to infer it from raw headings.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FormatAdvice {
    /// Typical number of sections among competitors that could be read.
    pub sections: usize,
    /// How many of them close with a FAQ block.
    pub with_faq: usize,
    /// How many could be read at all; the sample the advice rests on.
    pub sample: usize,
    pub headline: String,
    pub detail: String,
}

/// Heading titles that mark a FAQ block, in the languages we support.
///
/// Taken from headings actually seen on ranking pages. Polish in particular has
/// several spellings that share no common substring: "najczęstsze pytania" and
/// "najczęściej zadawane pytania" both occur, and the latter often appears
/// without the word FAQ anywhere in the heading.
const FAQ_MARKERS: [&str; 12] = [
    // Polish
    "najczęstsze pytania",
    "najczęściej zadawane",
    "często zadawane",
    "pytania i odpowiedzi",
    // Language independent
    "faq",
    // English
    "frequently asked",
    "common questions",
    // German
    "häufige fragen",
    "häufig gestellte",
    // Spanish
    "preguntas frecuentes",
    // French
    "questions fréquentes",
    "questions fréquemment",
];

impl Brief {
    /// Turns competitor structure into a concrete instruction about format.
    ///
    /// Returns `None` when too few competitors could be read to say anything
    /// honest; a recommendation from one page would be noise.
    pub fn format_advice(&self) -> Option<FormatAdvice> {
        let mut sizes: Vec<usize> = self
            .competitors
            .iter()
            .filter(|c| c.parsed)
            .map(|c| c.headings.len())
            .collect();
        if sizes.len() < 3 {
            return None;
        }
        sizes.sort_unstable();
        // Median rather than mean: one outlier with 40 headings should not
        // stretch the recommendation.
        let sections = sizes[sizes.len() / 2];
        let sample = sizes.len();

        let with_faq = self
            .competitors
            .iter()
            .filter(|c| c.parsed)
            .filter(|c| {
                c.headings.iter().any(|h| {
                    let t = h.title.to_lowercase();
                    FAQ_MARKERS.iter().any(|m| t.contains(m))
                })
            })
            .count();

        // A FAQ is worth recommending when a meaningful share of the pages that
        // rank actually use one.
        let faq_common = with_faq * 3 >= sample;

        let headline = match (sections, faq_common) {
            (0..=2, _) => "Short page or a list, not an article".to_string(),
            (s, true) => format!("Article of about {s} sections, closing with a FAQ"),
            (s, false) => format!("Article of about {s} sections"),
        };

        let mut detail =
            format!("Based on {sample} readable competitors: they use {sections} sections");
        if with_faq > 0 {
            detail.push_str(&format!(", and {with_faq} close with a FAQ"));
        } else {
            detail.push_str(", and none use a FAQ block");
        }
        detail.push('.');

        if self.ai_overview.is_some() {
            detail.push_str(
                " Google already answers this itself, so a general overview adds nothing:",
            );
            detail.push_str(" the value is in the specifics its summary cannot carry.");
        }

        Some(FormatAdvice {
            sections,
            with_faq,
            sample,
            headline,
            detail,
        })
    }

    /// Headings that several competitors share, strongest first.
    ///
    /// Agreement between independently ranking pages is the useful signal here:
    /// if four of five cover "why descaling matters", the section is expected.
    pub fn common_sections(&self) -> Vec<(String, usize)> {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for c in &self.competitors {
            // Count each competitor once per distinct heading.
            let mut seen: Vec<String> = Vec::new();
            for h in &c.headings {
                let key = h.title.trim().to_lowercase();
                if key.is_empty() || seen.contains(&key) {
                    continue;
                }
                seen.push(key.clone());
                match counts.iter_mut().find(|(k, _)| *k == key) {
                    Some((_, n)) => *n += 1,
                    None => counts.push((key, 1)),
                }
            }
        }
        counts.retain(|(_, n)| *n > 1);
        counts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        counts
    }

    /// Median domain authority of the competitors, 0-1000, if known.
    ///
    /// The median rather than the mean: one nespresso.com at 484 among
    /// blogs at 260 should not make a coffee topic look like a bank topic.
    pub fn median_domain_rank(&self) -> Option<i32> {
        let mut v: Vec<i32> = self
            .competitors
            .iter()
            .filter_map(|c| c.domain_rank)
            .collect();
        if v.is_empty() {
            return None;
        }
        v.sort_unstable();
        Some(v[v.len() / 2])
    }

    /// What the competition's authority means for someone entering the topic.
    ///
    /// Bands come from measured topics: coffee health at a median of 317
    /// (blogs and a health portal), mortgages at 548 (banks and finance
    /// portals). The thresholds sit between those, not at round numbers.
    pub fn difficulty(&self) -> Option<Difficulty> {
        let m = self.median_domain_rank()?;
        Some(if m < 350 {
            Difficulty::Open
        } else if m < 480 {
            Difficulty::Contested
        } else {
            Difficulty::Entrenched
        })
    }

    /// How many competitors yielded structure, for honest reporting in the UI.
    pub fn parsed_count(&self) -> usize {
        self.competitors.iter().filter(|c| c.parsed).count()
    }
}

/// A generated draft.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Draft {
    pub id: String,
    pub brief_id: String,
    pub status: String,
    pub error: Option<String>,
    pub model: String,
    pub content: Option<String>,
    pub created_at: String,
    /// "article" or "faq".
    pub kind: String,
    /// What was asked for, when this draft is a revision of an earlier one.
    #[serde(default)]
    pub instruction: Option<String>,
    /// Seconds since the writer picked it up, while it is being written
    #[serde(default)]
    pub elapsed: Option<i64>,
}

/// Renders a brief as markdown, suitable for pasting into an LLM or a doc.
///
/// Written as instructions about coverage rather than a list of keywords: the
/// point is which questions a piece must answer and which sections readers
/// expect, not which strings to repeat.
pub fn brief_markdown(b: &Brief) -> String {
    let mut m = String::new();
    m.push_str(&format!("# Content brief: {}\n\n", b.topic));

    // The recommendation comes first: it is the question a writer asks before
    // reading anything else.
    if let Some(a) = b.format_advice() {
        m.push_str(&format!(
            "## What to write\n\n**{}**\n\n{}\n\n",
            a.headline, a.detail
        ));
    }

    if let Some(ai) = &b.ai_overview {
        m.push_str("## What Google's AI already answers\n\n");
        m.push_str(ai);
        m.push_str("\n\n");
        if !b.ai_sources.is_empty() {
            m.push_str(&format!(
                "Cited sources: {}\n\nTo be cited alongside these, the piece has to answer the \
                 question at least as directly.\n\n",
                b.ai_sources.join(", ")
            ));
        }
    } else {
        m.push_str(
            "## No AI answer\n\nGoogle shows no AI overview for this topic, so classic ranking \
             still decides visibility.\n\n",
        );
    }

    if !b.questions.is_empty() {
        m.push_str("## Questions the piece must answer\n\n");
        for q in &b.questions {
            m.push_str(&format!("- {q}\n"));
        }
        m.push('\n');
    }

    let sections = b.common_sections();
    if !sections.is_empty() {
        m.push_str("## Sections the ranking pages agree on\n\n");
        for (title, n) in sections {
            m.push_str(&format!("- {title} (used by {n} competitors)\n"));
        }
        m.push('\n');
    }

    if !b.competitors.is_empty() {
        m.push_str(&format!(
            "## Competitors ({} found, {} readable)\n\n",
            b.competitors.len(),
            b.parsed_count()
        ));
        for c in &b.competitors {
            m.push_str(&format!("### #{} {}\n", c.rank, c.domain));
            if let Some(t) = &c.title {
                m.push_str(&format!("{t}\n"));
            }
            m.push_str(&format!("{}\n", c.url));
            for h in &c.headings {
                m.push_str(&format!(
                    "{} {}\n",
                    "#".repeat((h.level as usize).clamp(1, 6)),
                    h.title
                ));
            }
            m.push('\n');
        }
    }

    if !b.related.is_empty() {
        m.push_str("## Related searches\n\n");
        for r in &b.related {
            m.push_str(&format!("- {r}\n"));
        }
    }
    m
}

/// Renders a brief as a prompt ready to paste into any chat model.
///
/// Deliberately written as instructions about *coverage* rather than keywords.
/// The competitors' headings say which ground readers expect a piece to cover,
/// and Google's own answer says which ground is already taken; repeating strings
/// would produce the keyword-stuffed prose that ranked in 2015 and reads badly
/// now.
pub fn brief_prompt(b: &Brief) -> String {
    let mut p = String::new();

    p.push_str(&format!(
        "Write an article in {} for the search query: \"{}\". Every word of the output, \
         headings included, must be in that language; if any material below is in \
         another language, translate what you use and never copy it as is.\n\n",
        language_name(&b.language),
        b.topic
    ));

    if let Some(a) = b.format_advice() {
        p.push_str(&format!("## Format\n\n{}\n", a.headline));
        p.push_str(&format!("{}\n\n", a.detail));
    }

    if let Some(ai) = &b.ai_overview {
        p.push_str(
            "## What the search engine already answers\n\n\
             This summary is shown above the results, so readers see it without clicking. \
             Do not restate it. Go further: specifics, edge cases, numbers and situations \
             a summary cannot carry.\n\n",
        );
        p.push_str(&format!("```\n{}\n```\n\n", ai.trim()));

        // Naming the missing ground turns "go further" into something the model
        // can act on. These are subjects several ranking pages give a section to
        // and the summary never mentions.
        let gap = crate::aeo::topic_gap(b);
        if !gap.is_empty() {
            p.push_str(
                "### What that summary leaves out\n\n\
                 Pages that rank for this query cover these; the summary above does not. \
                 This is where a reader gains something by clicking, so give this ground \
                 real depth rather than a passing mention.\n\n",
            );
            for g in &gap {
                p.push_str(&format!(
                    "- {} (covered by {} of the ranking pages)\n",
                    g.title, g.competitors
                ));
            }
            p.push('\n');
        }
    }

    if !b.ai_answers.is_empty() {
        p.push_str(
            "## What an assistant already replies\n\n\
             Asked these questions, Perplexity gives the answers below and cites the sites \
             listed. A reader who asked an assistant has already been told this much, so \
             repeating it wins nothing. Be the page that carries what these answers cannot: \
             the conditions, the numbers, the cases where the short answer is wrong.\n\n",
        );
        for a in b.ai_answers.iter().take(3) {
            p.push_str(&format!("### {}\n\n", a.question));
            // Trimmed: the writer needs the shape and claims of the existing
            // answer, not eight hundred words of it in the prompt.
            let text: String = a.answer.chars().take(700).collect();
            p.push_str(&format!("```\n{}\n```\n", text.trim()));
            if !a.domains.is_empty() {
                p.push_str(&format!(
                    "Cited: {}\n\n",
                    a.domains
                        .iter()
                        .take(6)
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
            } else {
                p.push('\n');
            }
        }
    }

    if !b.questions.is_empty() {
        p.push_str(
            "## Questions the article must answer\n\n\
             These are real questions people ask about this topic. Answer each one \
             clearly. Broad ones deserve their own section; narrow ones can go in a \
             closing FAQ.\n\n",
        );
        for q in &b.questions {
            p.push_str(&format!("- {q}\n"));
        }
        p.push('\n');
    }

    let sections = b.common_sections();
    if !sections.is_empty() {
        p.push_str(
            "## Ground the ranking pages cover\n\n\
             Independent pages that rank for this query all cover these. Treat them as \
             expected coverage, not as headings to copy.\n\n",
        );
        for (title, n) in sections.iter().take(12) {
            p.push_str(&format!("- {title} (on {n} of the pages)\n"));
        }
        p.push('\n');
    }

    // A couple of real outlines help the model match the depth readers expect,
    // but only where the extracted headings look like an article. Some pages
    // yield a sidebar of unrelated posts ("Soja w chorobach tarczycy" under an
    // article about coffee), and feeding that to a model is pure noise.
    let examples: Vec<&Competitor> = b
        .competitors
        .iter()
        .filter(|c| c.headings.len() >= 4 && outline_looks_like_an_article(&c.headings, &b.topic))
        .take(2)
        .collect();
    if !examples.is_empty() {
        p.push_str("## How competing articles are structured\n\n");
        for c in examples {
            p.push_str(&format!("{}:\n", c.domain));
            for h in c.headings.iter().take(12) {
                p.push_str(&format!(
                    "  {} {}\n",
                    "-".repeat(h.level.clamp(1, 4) as usize),
                    h.title
                ));
            }
            p.push('\n');
        }
    }

    // Instructions ordered by measured effect. In the GEO benchmark (KDD 2024)
    // quotations, statistics and named sources gained 27-41% visibility in
    // generative answers, while keyword stuffing scored below an untouched page.
    // The "answer first" rule comes from how these engines quote: they lift a
    // passage, and a passage that needs its neighbours to make sense is not
    // quotable.
    p.push_str(
        "## Rules\n\n\
         - Open every section with its answer in the first sentence, then explain. \
         A reader who stops after that sentence should still have been answered, \
         and an assistant quoting it should not need the rest of the page.\n\
         - Attribute what can be attributed: name the study, body, manufacturer or \
         standard behind a claim. An unsourced figure is worth less than a sourced one.\n\
         - Quote a real source directly where one exists, rather than paraphrasing \
         everything in your own voice.\n\
         - Be concrete: name amounts, times, materials, models, prices where relevant.\n\
         - Say plainly when something depends on the situation, and on what.\n\
         - Write for a reader, not for a search engine. No keyword repetition.\n\
         - No filler introduction. Start where the reader's problem starts.\n\
         - Output markdown with ## headings.\n",
    );

    p
}

/// Renders a prompt for the FAQ block alone.
///
/// The People Also Ask questions are already phrased the way people ask them,
/// so they are usable as headings unchanged; what is missing is the answers.
/// Writing only those is a fraction of the cost of a whole article and fits a
/// page that already exists.
///
/// The answers must stand on their own, because this block is what assistants
/// and rich results quote, and a quoted answer arrives without its page.
pub fn faq_prompt(b: &Brief) -> String {
    let mut p = String::new();

    p.push_str(&format!(
        "Write a FAQ section in {} for the search query: \"{}\". Every word of the output, \
         questions included, must be in that language; translate any question below that \
         is not.\n\n",
        language_name(&b.language),
        b.topic
    ));

    p.push_str(
        "## The questions\n\n\
         These are the questions people actually ask, taken from the search results. \
         Keep them as the headings, in this order, with their wording intact. Fix only \
         obvious capitalisation or punctuation.\n\n",
    );
    for q in &b.questions {
        p.push_str(&format!("- {q}\n"));
    }
    p.push('\n');

    if let Some(ai) = &b.ai_overview {
        p.push_str(
            "## What the search engine already says\n\n\
             Readers see this without clicking, so do not repeat it. Where an answer \
             overlaps, add the specifics this summary leaves out.\n\n",
        );
        p.push_str(&format!("```\n{}\n```\n\n", ai.trim()));
    }

    p.push_str(
        "## How to answer\n\n\
         - Answer in the first sentence, then explain. Never build up to the answer.\n\
         - Two to five sentences per question. These are answers, not sections.\n\
         - Each answer must make sense on its own, quoted away from the others.\n\
         - Be concrete: amounts, times, temperatures, prices where they apply.\n\
         - Name the source of a claim where there is one: the study, body or maker. \
         A quoted answer travels without your page, so it has to carry its own authority.\n\
         - Say plainly when the answer depends on the situation, and on what.\n\
         - No introduction and no closing summary. Start at the first question.\n\
         - Output markdown: `## question` followed by the answer.\n",
    );

    p
}

/// Whether an extracted outline reads like one article rather than a page of
/// links.
///
/// Signal used: an article's headings share vocabulary with its topic, while a
/// sidebar of recent posts does not. Requiring only a quarter of headings to
/// overlap keeps genuine outlines that use synonyms.
fn outline_looks_like_an_article(headings: &[Heading], topic: &str) -> bool {
    let topic_words: Vec<String> = topic
        .to_lowercase()
        .split_whitespace()
        .filter(|w| w.chars().count() > 3)
        .map(|w| w.chars().take(5).collect())
        .collect();
    if topic_words.is_empty() {
        return true;
    }
    let related = headings
        .iter()
        .filter(|h| {
            let t = h.title.to_lowercase();
            topic_words.iter().any(|w| t.contains(w.as_str()))
        })
        .count();
    related * 4 >= headings.len()
}

/// Human-readable language name for the prompt's opening line.
pub fn language_name(code: &str) -> &'static str {
    match code {
        "pl" => "Polish",
        "de" => "German",
        "es" => "Spanish",
        "fr" => "French",
        _ => "English",
    }
}

/// One week of a Google Trends index.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrendPoint {
    pub date: String,
    pub v: i64,
}

/// A related query from Google Trends, with its relative index.
///
/// In the `top` list the value is 0-100 relative to the loudest. In the
/// `rising` list it is the percent growth, or a very large number ("breakout")
/// when the query was too small to measure a year ago.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TrendQuery {
    pub query: String,
    pub value: i64,
}

/// How a search's topic looks on YouTube, from Google Trends.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct YoutubeCheck {
    pub keyword: String,
    pub weekly: Vec<TrendPoint>,
    pub weekly_web: Vec<TrendPoint>,
    pub top: Vec<TrendQuery>,
    pub rising: Vec<TrendQuery>,
    pub checked_at: String,
}

impl YoutubeCheck {
    /// Average YouTube index over the period, 0-100.
    pub fn youtube_mean(&self) -> f64 {
        mean(&self.weekly)
    }

    pub fn web_mean(&self) -> f64 {
        mean(&self.weekly_web)
    }

    /// Weeks with no measurable YouTube interest at all.
    pub fn youtube_zero_weeks(&self) -> usize {
        self.weekly.iter().filter(|p| p.v == 0).count()
    }

    /// Change of the last quarter against the one before, in percent, on
    /// YouTube. None when the earlier quarter was silent.
    pub fn youtube_quarter_change(&self) -> Option<i64> {
        quarter_change(&self.weekly)
    }

    pub fn web_quarter_change(&self) -> Option<i64> {
        quarter_change(&self.weekly_web)
    }
}

fn mean(points: &[TrendPoint]) -> f64 {
    if points.is_empty() {
        return 0.0;
    }
    points.iter().map(|p| p.v as f64).sum::<f64>() / points.len() as f64
}

fn quarter_change(points: &[TrendPoint]) -> Option<i64> {
    if points.len() < 26 {
        return None;
    }
    // A negative observation is invalid, not a decline. Widen before adding
    // or scaling so valid large counts cannot wrap or panic.
    if points.iter().rev().take(26).any(|p| p.v < 0) {
        return None;
    }
    let recent: i128 = points.iter().rev().take(13).map(|p| i128::from(p.v)).sum();
    let before: i128 = points
        .iter()
        .rev()
        .skip(13)
        .take(13)
        .map(|p| i128::from(p.v))
        .sum();
    if before == 0 {
        return None;
    }
    i64::try_from((recent - before) * 100 / before).ok()
}

/// A video YouTube ranks for a phrase.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct YoutubeVideo {
    pub title: String,
    pub channel: String,
    pub views: i64,
    /// YouTube's own wording, "9 months ago", in the market's language.
    pub age: String,
    pub url: String,
    #[serde(default)]
    pub seconds: i64,
}

/// What gets watched under a phrase on YouTube: the top ten videos' views.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct YoutubeAppetite {
    pub phrase: String,
    pub videos: i32,
    /// Clips under a minute dropped from the top ten. On the first live
    /// run "ing kredyt hipoteczny" scored 11.9M views, and 10M of them were
    /// ING's 15-second adverts: bought views, not an audience.
    #[serde(default)]
    pub ads_dropped: i32,
    pub views_top10: i64,
    pub views_median: i64,
    pub fresh: i32,
    pub top: Vec<YoutubeVideo>,
    pub checked_at: String,
}

/// One topic in a YouTube comparison.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct YoutubeCompareRow {
    pub keyword: String,
    /// Mean YouTube index, relative to the loudest topic in the set.
    pub youtube: f64,
    /// Mean web-search index, same scale, same set.
    pub web: f64,
    /// Monthly Google searches, a real count, fetched alongside. YouTube has
    /// no equivalent; this is the one absolute number on the row.
    #[serde(default)]
    pub google_volume: Option<i64>,
    /// Estimated monthly YouTube searches, only when an anchor was given.
    pub estimate: Option<i64>,
}

/// Several topics on YouTube side by side, optionally scaled to real numbers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct YoutubeCompare {
    pub id: String,
    pub language: String,
    pub country: String,
    pub rows: Vec<YoutubeCompareRow>,
    pub anchor: Option<String>,
    pub anchor_volume: Option<i64>,
    pub created_at: String,
}

#[cfg(test)]
mod asked_tests {
    use super::Suggestion;

    fn s(ai: i64, google: i64) -> Suggestion {
        let mut x = Suggestion::new("x", "", "");
        x.ai_volume = Some(ai);
        x.search_volume = Some(google);
        x
    }

    #[test]
    fn asked_follows_the_measured_pairs() {
        assert!(s(i64::MAX, i64::MAX).is_asked());
        assert!(!s(5, i64::MAX).is_asked());
        assert!(!s(i64::MIN, 50).is_asked());
        assert!(s(38, 590).is_asked());
        assert!(s(12, 50).is_asked());
        assert!(s(13, 90).is_asked());
        assert!(s(10, 110).is_asked());
        assert!(!s(231, 40_500).is_asked());
        assert!(!s(105, 165_000).is_asked());
        assert!(!s(5, 40_500).is_asked());
        // Below the floors nothing qualifies, however high the ratio.
        assert!(!s(4, 50).is_asked());
        assert!(!s(50, 40).is_asked());
    }

    #[test]
    fn a_reordered_seed_is_recognised() {
        let x = Suggestion::new("hipoteczny kredyt", "", "");
        assert!(x.is_permutation_of("kredyt hipoteczny"));
        assert!(x.is_permutation_of("Kredyt Hipoteczny"));
        let y = Suggestion::new("kredyt hipoteczny bank", "", "");
        assert!(!y.is_permutation_of("kredyt hipoteczny"));
    }
}

#[cfg(test)]
mod bing_tests {
    use super::bing_volume_available;

    #[test]
    fn bing_volume_exists_for_six_countries_only() {
        assert!(bing_volume_available("en", "us"));
        assert!(bing_volume_available("en", "GB"));
        assert!(bing_volume_available("de", "de"));
        assert!(bing_volume_available("fr", "fr"));
        // Measured: no Polish location in Bing's list at all.
        assert!(!bing_volume_available("pl", "pl"));
        // Country alone is not enough; the language must be one Bing prices.
        assert!(!bing_volume_available("es", "es"));
        assert!(!bing_volume_available("pl", "us"));
    }
}

#[cfg(test)]
mod tracked_page_tests {
    use super::*;

    #[test]
    fn rank_movement_is_unknown_when_difference_cannot_be_represented() {
        let mut page = TrackedPage {
            id: String::new(),
            url: String::new(),
            topic: String::new(),
            language: String::new(),
            country: String::new(),
            phrases: vec![],
            enabled: true,
            created_at: String::new(),
            checks: [i32::MAX, i32::MIN]
                .into_iter()
                .map(|rank| PageCheck {
                    best_rank: Some(rank),
                    ranks: vec![],
                    cited: None,
                    checked_at: String::new(),
                    day: String::new(),
                })
                .collect(),
        };
        assert_eq!(page.movement(), None);
        page.checks[0].best_rank = Some(3);
        page.checks[1].best_rank = Some(8);
        assert_eq!(page.movement(), Some(-5));
        page.checks.clear();
        assert_eq!(page.movement(), None);
    }
}

#[cfg(test)]
mod youtube_tests {
    use super::*;

    fn pts(vs: &[i64]) -> Vec<TrendPoint> {
        vs.iter()
            .map(|v| TrendPoint {
                date: String::new(),
                v: *v,
            })
            .collect()
    }

    #[test]
    fn quarter_change_compares_last_13_weeks_to_the_13_before() {
        let mut v = vec![10; 13];
        v.extend(vec![20; 13]);
        assert_eq!(quarter_change(&pts(&v)), Some(100));
        let mut v = vec![20; 13];
        v.extend(vec![10; 13]);
        assert_eq!(quarter_change(&pts(&v)), Some(-50));
    }

    #[test]
    fn quarter_change_is_unknown_when_the_earlier_quarter_was_silent() {
        let mut v = vec![0; 13];
        v.extend(vec![5; 13]);
        assert_eq!(quarter_change(&pts(&v)), None);
        assert_eq!(quarter_change(&pts(&[1, 2, 3])), None);
    }

    #[test]
    fn quarter_change_handles_extreme_or_invalid_observations() {
        assert_eq!(quarter_change(&pts(&[i64::MAX; 26])), Some(0));
        assert_eq!(quarter_change(&pts(&[i64::MIN; 26])), None);
        let mut values = vec![i64::MAX; 13];
        values.extend([0; 13]);
        assert_eq!(quarter_change(&pts(&values)), Some(-100));
        let mut values = vec![1; 13];
        values.extend([i64::MAX; 13]);
        assert_eq!(
            quarter_change(&pts(&values)),
            None,
            "unrepresentable change is unknown"
        );
    }
}

#[cfg(test)]
mod question_volume_tests {
    use super::*;

    #[test]
    fn questions_sort_by_ai_then_google_then_original_order() {
        let mut b: Brief = serde_json::from_value(serde_json::json!({
            "id": "x", "topic": "t", "language": "pl", "country": "pl", "status": "done",
            "error": null, "ai_overview": null, "ai_sources": [], "related": [],
            "competitors": [], "created_at": "",
            "questions": ["Jakie są nowe komedie?", "Jakie są 10 najlepszych komedii?", "Co warto obejrzeć?", "Nieznane?"]
        }))
        .unwrap();
        b.question_volumes.insert(volume_key("Jakie są 10 najlepszych komedii?"), QuestionVolume { google: None, ai: Some(170) });
        b.question_volumes.insert(volume_key("Co warto obejrzeć?"), QuestionVolume { google: Some(50), ai: Some(22) });
        b.question_volumes.insert(volume_key("Jakie są nowe komedie?"), QuestionVolume { google: None, ai: Some(1) });
        let order: Vec<String> = b.questions_by_volume().into_iter().map(|(q, _)| q).collect();
        assert_eq!(order, ["Jakie są 10 najlepszych komedii?", "Co warto obejrzeć?", "Jakie są nowe komedie?", "Nieznane?"]);
    }
}


/// A project as the switcher and API show it.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectInfo {
    pub id: String,
    pub name: String,
    pub role: String,
    pub current: bool,
}

/// A project with a little activity summary, for the projects page.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ProjectCard {
    pub id: String,
    pub name: String,
    pub role: String,
    pub current: bool,
    pub searches: i64,
    pub briefs: i64,
    pub drafts: i64,
    pub last_activity: Option<String>,
    pub domain: Option<String>,
}

/// An API token, without its secret.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TokenInfo {
    pub id: String,
    pub name: String,
    pub prefix: String,
    pub created_at: String,
    pub last_used_at: Option<String>,
    pub revoked: bool,
}

/// A token just created; the secret is shown once.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct NewToken {
    pub token: TokenInfo,
    pub secret: String,
}

/// Sign-in configuration the browser needs.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AuthInfo {
    pub clerk: bool,
    pub publishable_key: Option<String>,
}

#[cfg(test)]
mod outline_tests {
    use super::*;

    fn with_questions(qs: &[(&str, Option<i64>)]) -> Brief {
        let mut volumes = std::collections::HashMap::new();
        for (q, ai) in qs {
            volumes.insert(volume_key(q), QuestionVolume { google: None, ai: *ai });
        }
        Brief {
            id: "x".into(),
            topic: "jakie są 10 najlepszych komedii?".into(),
            language: "pl".into(),
            country: "pl".into(),
            status: "done".into(),
            error: None,
            ai_overview: None,
            ai_sources: vec![],
            questions: qs.iter().map(|q| q.0.to_string()).collect(),
            related: vec![],
            competitors: vec![],
            ai_answers: vec![],
            question_volumes: volumes,
            created_at: String::new(),
        }
    }

    #[test]
    fn asked_questions_become_sections_and_the_rest_the_faq() {
        let b = with_questions(&[
            ("Jakie 10 filmów warto obejrzeć?", Some(216)),
            ("Jakie są komedie romantyczne?", Some(28)),
            ("Jakie są 20 najlepszych komedii?", Some(6)),
            ("Jaka komedia na wieczór?", Some(0)),
            ("Jakie komedie wszech czasów?", None),
        ]);
        let o = b.outline();
        assert_eq!(o.h1, "Jakie są 10 najlepszych komedii?");
        let titles: Vec<&str> = o.sections.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles, ["Jakie 10 filmów warto obejrzeć?", "Jakie są komedie romantyczne?"]);
        assert_eq!(o.sections[0].note, "Most asked: 216 AI asks a month");
        assert_eq!(o.faq.len(), 3);
    }

    #[test]
    fn no_more_than_five_sections_from_questions() {
        let qs: Vec<(String, Option<i64>)> = (0..8).map(|i| (format!("Pytanie {i}?"), Some(100))).collect();
        let refs: Vec<(&str, Option<i64>)> = qs.iter().map(|(q, v)| (q.as_str(), *v)).collect();
        let o = with_questions(&refs).outline();
        assert_eq!(o.sections.len(), 5);
        assert_eq!(o.faq.len(), 3);
    }
}

#[cfg(test)]
mod noise_tests {
    use super::{is_noise, Suggestion};

    fn s(t: &str, v: Option<i64>) -> Suggestion {
        let mut x = Suggestion::new(t, "related", "");
        x.search_volume = v;
        x
    }

    #[test]
    fn letter_completions_are_noise_and_topics_are_not() {
        for n in ["kawa h2", "kawa er5", "q kawa", "kawa x", "które", "jakim", "co ken", "kawa q30", "kawa obi", "xtb kawa", "kawa gif"] {
            assert!(is_noise("kawa", &s(n, None)), "{n} should be noise");
        }
        for t in ["kawa z diabłem", "kawa bezkofeinowa", "jak parzyć kawę", "jaka kawa", "kawa film", "kawasaki"] {
            assert!(!is_noise("kawa", &s(t, None)), "{t} should stay");
        }
        assert!(!is_noise("kawa", &s("kawa h2", Some(90))), "measured searches are never noise");
    }
}
