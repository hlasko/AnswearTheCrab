//! Keeping research in the market's language.
//!
//! Google's PL results for "dobra komedia netflix" included a Portuguese list
//! ("13 melhores filmes de comédia na Netflix") and Russian and Turkish pages,
//! because brand queries pull in pages from every market. Their headings then
//! ended up in the brief and in drafts. A page counts as off-language when its
//! title and description clearly read as another supported language, or are
//! written in a non-Latin script while the market is Latin.

/// Common short words per language. Short function words carry the signal:
/// they appear in nearly every sentence and rarely across languages.
const WORDS: &[(&str, &[&str])] = &[
    ("pl", &["i", "w", "na", "z", "do", "jak", "się", "nie", "jest", "dla", "czy", "co", "oraz", "to", "od", "po", "najlepsze", "które", "przez"]),
    ("en", &["the", "and", "of", "to", "in", "for", "with", "is", "on", "best", "how", "what", "your", "you", "are"]),
    ("de", &["der", "die", "das", "und", "mit", "für", "ist", "nicht", "ein", "eine", "auf", "den", "von", "zu", "beste"]),
    ("es", &["el", "la", "los", "las", "de", "y", "en", "para", "con", "que", "por", "mejores", "una", "del"]),
    ("fr", &["le", "la", "les", "de", "des", "et", "en", "pour", "avec", "une", "du", "est", "meilleurs"]),
    ("pt", &["os", "as", "de", "e", "em", "para", "com", "que", "na", "no", "melhores", "uma", "filmes", "ver", "do", "da"]),
    ("it", &["il", "la", "gli", "di", "e", "in", "per", "con", "che", "migliori", "una", "del", "della"]),
    ("cs", &["v", "a", "je", "na", "pro", "nejlepší", "filmy", "žánru", "jak", "se", "které", "ve"]),
    ("tr", &["ve", "bir", "için", "ile", "bu", "en", "izlemeye", "değer", "olan"]),
];

/// Letters that only some languages use; one is strong evidence.
const LETTERS: &[(&str, &[char])] = &[
    ("pl", &['ą', 'ę', 'ł', 'ń', 'ś', 'ź', 'ż', 'ć']),
    ("de", &['ß', 'ä', 'ö', 'ü']),
    ("es", &['ñ', '¿', '¡']),
    ("pt", &['ã', 'õ', 'ç']),
    ("tr", &['ı', 'ğ', 'ş']),
    ("cs", &['ě', 'ř', 'ů', 'ť', 'ď', 'ň']),
];

fn score(text: &str, lang: &str) -> usize {
    let lower = text.to_lowercase();
    let words = WORDS
        .iter()
        .find(|(l, _)| *l == lang)
        .map(|(_, w)| *w)
        .unwrap_or(&[]);
    let w = lower
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| words.contains(t))
        .count();
    let l = LETTERS
        .iter()
        .find(|(l, _)| *l == lang)
        .map(|(_, cs)| lower.chars().filter(|c| cs.contains(c)).count())
        .unwrap_or(0);
    w + 2 * l
}

/// Share of letters outside the Latin script.
fn non_latin_share(text: &str) -> f32 {
    let letters: Vec<char> = text.chars().filter(|c| c.is_alphabetic()).collect();
    if letters.is_empty() {
        return 0.0;
    }
    let foreign = letters
        .iter()
        .filter(|c| !(c.is_ascii() || ('\u{00C0}'..='\u{024F}').contains(*c)))
        .count();
    foreign as f32 / letters.len() as f32
}

/// True when `text` is clearly not in `market_lang`. Unclear cases (too few
/// words, mixed, brand names only) count as matching: dropping a good page is
/// worse than keeping a borderline one.
pub fn is_foreign(text: &str, market_lang: &str) -> bool {
    let market = market_lang.trim().to_lowercase();
    if non_latin_share(text) > 0.5 {
        return true;
    }
    let mine = score(text, &market);
    let best_other = WORDS
        .iter()
        .map(|(l, _)| *l)
        .filter(|l| *l != market)
        .map(|l| score(text, l))
        .max()
        .unwrap_or(0);
    best_other >= 3 && best_other >= 2 * mine + 2
}

/// Country-code TLDs that mark a site as serving another market.
const CC_TLDS: &[&str] = &[
    "ru", "ua", "by", "kz", "cz", "sk", "tr", "pt", "br", "es", "it", "fr", "de", "nl", "hu",
    "ro", "bg", "gr", "jp", "cn", "kr", "pl", "uk", "at", "ch", "se", "no", "dk", "fi", "mx", "ar",
];

/// True when `host` sits on another country's TLD than `country`'s.
/// Generic TLDs (.com, .org, .net) never count: they serve every market.
pub fn foreign_tld(host: &str, country: &str) -> bool {
    let tld = host.rsplit('.').next().unwrap_or("").to_lowercase();
    let mine = match country.to_lowercase().as_str() {
        "gb" => "uk".to_string(),
        c => c.to_string(),
    };
    CC_TLDS.contains(&tld.as_str()) && tld != mine
}

#[cfg(test)]
mod tests {
    #[test]
    fn foreign_tld_ignores_generic_and_own_country() {
        assert!(super::foreign_tld("kinootsev.ru", "pl"));
        assert!(super::foreign_tld("csfd.cz", "pl"));
        assert!(!super::foreign_tld("filmweb.pl", "pl"));
        assert!(!super::foreign_tld("netflix.com", "pl"));
        assert!(!super::foreign_tld("bbc.co.uk", "gb"));
    }

    use super::*;

    #[test]
    fn spots_the_pages_from_the_bad_brief() {
        assert!(is_foreign(
            "13 melhores filmes de comédia na Netflix para ver em 2026 Assistir filmes de comédia pode ser um dos melhores programas",
            "pl"
        ));
        assert!(is_foreign("netflix'te izlemeye değer komedi içerikleri", "pl"));
        assert!(is_foreign("Лучшие комедии Netflix", "pl"));
        assert!(is_foreign("Nejlepší filmy Netflix v žánru Komedie", "pl"));
    }

    #[test]
    fn keeps_market_pages_and_unclear_ones() {
        assert!(!is_foreign("Najlepsze komedie romantyczne dostępne na Netflix", "pl"));
        assert!(!is_foreign("Prawdziwa dominacja. Polacy na Netflixie oglądają jeden film", "pl"));
        assert!(!is_foreign("Netflix", "pl"));
        assert!(!is_foreign("Dobre komedie/sitcomy : r/netflix", "pl"));
        assert!(!is_foreign("Top 10 Comedy movies in netflix", "en"));
    }
}
