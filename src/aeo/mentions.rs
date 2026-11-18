//! Brand mentions inside the AI answer text.
//!
//! A citation is a link; a mention is the brand's name in the answer itself.
//! "Netflix" can be named five times in an AI overview that cites only
//! filmweb.pl, and for visibility that matters too. Polish inflects brand
//! names ("Netflixa", "Netflixie", "Zwierciadła"), so a word counts when it
//! starts with the brand's stem and adds at most a short ending. Diacritics
//! are folded so "zwierciadlo.pl" matches "Zwierciadło".

/// Second-level labels that are not the brand: "bbc.co.uk" is "bbc".
const GENERIC_SLD: &[&str] = &["co", "com", "org", "net", "gov", "edu", "ac", "biz", "info"];

/// Case endings accepted after the brand stem (diacritics already folded).
/// A closed list rather than "any short tail": "kawa" must match "kawy"
/// but not "kawałek".
const ENDINGS: &[&str] = &[
    "", "a", "u", "y", "e", "i", "o", "ie", "em", "om", "owi", "ach", "ami", "ow", "s",
];

/// Brand name a domain stands for: "www.netflix.pl" -> "netflix".
pub fn brand_from_domain(domain: &str) -> String {
    let d = super::normalise_domain(domain);
    let labels: Vec<&str> = d.split('.').filter(|l| !l.is_empty()).collect();
    let pick = match labels.len() {
        0 => "",
        1 => labels[0],
        n => {
            let sld = labels[n - 2];
            if GENERIC_SLD.contains(&sld) && n >= 3 {
                labels[n - 3]
            } else {
                sld
            }
        }
    };
    pick.to_string()
}

/// Lowercase with Polish (and common Latin) diacritics removed.
fn fold(s: &str) -> String {
    s.to_lowercase()
        .chars()
        .map(|c| match c {
            'ą' | 'à' | 'á' | 'â' | 'ä' => 'a',
            'ć' | 'ç' => 'c',
            'ę' | 'è' | 'é' | 'ê' | 'ë' => 'e',
            'ł' => 'l',
            'ń' | 'ñ' => 'n',
            'ó' | 'ò' | 'ô' | 'ö' => 'o',
            'ś' | 'ß' => 's',
            'ź' | 'ż' => 'z',
            'ü' | 'ú' | 'ù' => 'u',
            'í' | 'ì' => 'i',
            other => other,
        })
        .collect()
}

/// How many times `brand` is named in `text`, inflected forms included.
///
/// Brand stems also absorb a trailing vowel: "zwierciadlo" is matched as
/// "zwierciadl" so the genitive "Zwierciadła" counts.
pub fn count(text: &str, brand: &str) -> usize {
    let b = fold(brand.trim());
    // Hyphens and dots are part of a brand ("x-kom", "allegro.pl").
    let b: String = b.chars().filter(|c| c.is_alphanumeric()).collect();
    if b.chars().count() < 3 {
        return 0;
    }
    let stem: String = if b.chars().count() >= 4 && b.ends_with(['a', 'e', 'o', 'y', 'i']) {
        b.chars().take(b.chars().count() - 1).collect()
    } else {
        b.clone()
    };
    let folded = fold(text);
    // Join "x-kom" style tokens by dropping inner punctuation per word.
    folded
        .split(|c: char| c.is_whitespace() || matches!(c, '.' | ',' | ';' | ':' | '(' | ')' | '"' | '!' | '?' | '/' | '–' | '—'))
        .map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
        .filter(|w| {
            w.strip_prefix(stem.as_str())
                .is_some_and(|ending| ENDINGS.contains(&ending))
        })
        .count()
}

/// Mention counts for the brands behind `domains`, most-mentioned first,
/// zero counts dropped and duplicates merged.
pub fn brands_in(text: &str, domains: &[String]) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for d in domains {
        let brand = brand_from_domain(d);
        if brand.is_empty() || out.iter().any(|(b, _)| *b == brand) {
            continue;
        }
        let n = count(text, &brand);
        if n > 0 {
            out.push((brand, n));
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brand_from_domain_takes_the_name_not_the_suffix() {
        assert_eq!(brand_from_domain("netflix.pl"), "netflix");
        assert_eq!(brand_from_domain("https://www.filmweb.pl/x"), "filmweb");
        assert_eq!(brand_from_domain("bbc.co.uk"), "bbc");
        assert_eq!(brand_from_domain("blog.kawa.pl"), "kawa");
    }

    #[test]
    fn counts_polish_inflections_and_diacritics() {
        let t = "Komedie w serwisie Netflix. Na Netflixie i u Netflixa. Netflixowi. \
                 Artykuł Zwierciadła, blog Zwierciadło.";
        assert_eq!(count(t, "netflix"), 4);
        assert_eq!(count(t, "zwierciadlo"), 2);
    }

    #[test]
    fn does_not_match_longer_unrelated_words() {
        assert_eq!(count("kawasaki i kawałek", "kawa"), 0);
        assert_eq!(count("kawa, kawy, kawie", "kawa"), 3);
        assert_eq!(count("netflixandchillparty", "netflix"), 0);
    }

    #[test]
    fn brands_in_orders_by_count_and_skips_zero() {
        let t = "Filmweb ma ranking. Netflix, Netflixa, Netflixie.";
        let r = brands_in(
            t,
            &["netflix.pl".into(), "www.filmweb.pl".into(), "viva.pl".into()],
        );
        assert_eq!(r, vec![("netflix".into(), 3), ("filmweb".into(), 1)]);
    }
}
