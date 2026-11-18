//! One topic, used across the page so every section tells the same research:
//! "ekspres do kawy". Volumes are monthly searches in Poland (illustrative).

pub const TOPIC: &str = "ekspres do kawy";

pub struct Q {
    pub m: &'static str,
    pub t: &'static str,
    pub v: u32,
}

pub const MODS: [&str; 6] = ["jak", "czy", "dlaczego", "który", "gdzie", "ile"];

pub const QUESTIONS: [Q; 12] = [
    Q { m: "jak", t: "jak odkamienić ekspres do kawy", v: 14800 },
    Q { m: "jak", t: "jak wybrać ekspres do kawy", v: 6600 },
    Q { m: "czy", t: "czy warto kupić ekspres kolbowy", v: 2900 },
    Q { m: "czy", t: "czy przelewowy robi dobrą kawę", v: 880 },
    Q { m: "dlaczego", t: "dlaczego ekspres nie spienia", v: 1900 },
    Q { m: "dlaczego", t: "dlaczego kawa jest kwaśna", v: 1300 },
    Q { m: "który", t: "który ekspres do kawy do domu", v: 9900 },
    Q { m: "który", t: "który ekspres kolbowy na start", v: 720 },
    Q { m: "gdzie", t: "gdzie oddać ekspres do naprawy", v: 1600 },
    Q { m: "gdzie", t: "gdzie kupić ekspres na raty", v: 590 },
    Q { m: "ile", t: "ile kosztuje dobry ekspres", v: 5400 },
    Q { m: "ile", t: "ile prądu zużywa ekspres", v: 2400 },
];

/// Polish number format: groups of three from 10 000 up, with a no-break space
/// (Polish leaves four-digit numbers whole).
pub fn fmt(n: u32) -> String {
    let s = n.to_string();
    if n < 10_000 {
        return s;
    }
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(ch);
    }
    out
}

pub fn fmt_f(n: f64) -> String {
    fmt(n.max(0.0).round() as u32)
}

/// Local 0..1 of p between a and b
pub fn seg(p: f64, a: f64, b: f64) -> f64 {
    ((p - a) / (b - a)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_from_ten_thousand() {
        assert_eq!(fmt(9900), "9900");
        assert_eq!(fmt(14800), "14\u{a0}800");
        assert_eq!(fmt(1284), "1284");
        assert_eq!(fmt(121000), "121\u{a0}000");
    }
}
