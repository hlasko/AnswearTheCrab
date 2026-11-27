//! Sections 00 and 01 of the clean landing, drawn as text: a grid of
//! characters with a class per cell, turned into HTML for a <pre>. Pure, so
//! the server renders the first state and the browser redraws it as the page
//! scrolls. `t` is a position on the section's timeline, not a clock.

use super::data::fmt;

/// A grid of characters, each with a CSS class (empty for none)
pub struct Grid {
    w: usize,
    ch: Vec<Vec<char>>,
    k: Vec<Vec<&'static str>>,
}

impl Grid {
    pub fn new(w: usize, h: usize) -> Self {
        Self { w, ch: vec![vec![' '; w]; h], k: vec![vec![""; w]; h] }
    }

    /// Writes `s` from column `c` on row `r`; whatever falls outside is dropped
    pub fn put(&mut self, r: usize, c: isize, s: &str, k: &'static str) {
        let Some(row) = self.ch.get_mut(r) else { return };
        let Some(kr) = self.k.get_mut(r) else { return };
        for (i, x) in s.chars().enumerate() {
            let col = c + i as isize;
            if col < 0 || col as usize >= self.w {
                continue;
            }
            row[col as usize] = x;
            kr[col as usize] = k;
        }
    }

    /// One line per row, runs of a class wrapped in a span, trailing blanks cut
    pub fn html(&self) -> String {
        let mut out = String::new();
        for (r, row) in self.ch.iter().enumerate() {
            if r > 0 {
                out.push('\n');
            }
            let end = row.iter().rposition(|c| *c != ' ').map_or(0, |i| i + 1);
            let mut cur = "";
            let mut open = false;
            for (c, x) in row.iter().take(end).enumerate() {
                let k = self.k[r][c];
                if k != cur || (c == 0 && !k.is_empty()) {
                    if open {
                        out.push_str("</span>");
                        open = false;
                    }
                    if !k.is_empty() {
                        out.push_str(&format!("<span class=\"{k}\">"));
                        open = true;
                    }
                    cur = k;
                }
                match x {
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    '&' => out.push_str("&amp;"),
                    _ => out.push(*x),
                }
            }
            if open {
                out.push_str("</span>");
            }
        }
        out
    }
}

fn len(s: &str) -> usize {
    s.chars().count()
}

/// Cut to `n` characters, an ellipsis marking the cut
fn fit(s: &str, n: usize) -> String {
    if len(s) <= n {
        s.to_string()
    } else {
        let mut o: String = s.chars().take(n.saturating_sub(1)).collect();
        o.push('…');
        o
    }
}

pub const QUESTIONS: [(&str, &str, u32); 6] = [
    ("jak odkamienić ekspres do kawy", "jak", 14800),
    ("który ekspres do kawy do domu", "który", 9900),
    ("jak wybrać ekspres do kawy", "jak", 6600),
    ("ile kosztuje dobry ekspres", "ile", 5400),
    ("czy warto kupić ekspres kolbowy", "czy", 2900),
    ("gdzie oddać ekspres do naprawy", "gdzie", 1600),
];

/// Local 0..1 of `t` between `a` and `b`
fn seg(t: f64, a: f64, b: f64) -> f64 {
    ((t - a) / (b - a)).clamp(0.0, 1.0)
}

/// Ease out, so counts and bars settle rather than stop
fn ease(x: f64) -> f64 {
    1.0 - (1.0 - x).powi(3)
}

/// The first `share` of `s`, by characters
fn part(s: &str, share: f64) -> String {
    let n = (len(s) as f64 * share.clamp(0.0, 1.0)).round() as usize;
    s.chars().take(n).collect()
}

const SPIN: [&str; 8] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧"];

/// Length of 00's timeline; the page maps its scroll onto 0..APP_END
pub const APP_END: f64 = 10.0;

/// 00: the app as text, in keyframes along `t` (0..10):
/// 0–0.5 an empty field, the cursor blinking; 0.5–2.2 the topic is typed;
/// 2.2–2.7 Szukaj is pressed; 2.7–3.3 a spinner while it looks; 3.3–6 the
/// count runs up while each question types itself out, its bar grows and its
/// volume counts; 6–7.4 the column header and a pointer settle on the top
/// question; 7.4–8.6 a summary line is typed; the rest holds.
/// `clock` (seconds) only drives the blinking cursor and the spinner.
pub fn app(t: f64, w: usize, clock: f64) -> String {
    let w = w.max(40);
    let mut g = Grid::new(w, 15);
    let wi = w as isize;
    let narrow = w < 70;
    g.put(0, 0, &format!("── app.monoask.com/szukaj {}", "─".repeat(w.saturating_sub(26))), "f");
    g.put(14, 0, &"─".repeat(w), "f");

    // the search line
    let topic = "ekspres do kawy";
    let typed = part(topic, seg(t, 0.5, 2.2));
    let (mk, at) = if narrow { ("PL", 6) } else { ("PL · polski", 16) };
    g.put(2, 2, mk, "d");
    g.put(2, at - 2, "│", "f");
    g.put(2, at, &typed, "i");
    let blink = (clock * 2.0).floor() as i64 % 2 == 0;
    if t < 2.2 && (blink || (0.5..2.2).contains(&t)) {
        g.put(2, at + len(&typed) as isize, "▏", "a");
    }
    let btn = if narrow { "[ → ]" } else { "[ Szukaj → ]" };
    let pressed = (2.2..2.7).contains(&t);
    g.put(2, wi - 2 - len(btn) as isize, btn, if pressed { "ap" } else { "a" });

    // looking, then the count
    if (2.7..3.3).contains(&t) {
        let i = ((clock * 12.0) as usize) % SPIN.len();
        let dots = ".".repeat(1 + ((seg(t, 2.7, 3.3) * 3.0) as usize).min(2));
        g.put(4, 2, &format!("{} szukam pytań{dots}", SPIN[i]), "d");
    } else if t >= 3.3 {
        g.put(4, 2, "znalezione pytania", "d");
        let found = ease(seg(t, 3.3, 6.0)) * 736.0;
        let fs = fmt(found.round() as u32);
        g.put(4, wi - 2 - len(&fs) as isize, &fs, "b");
    }
    if t >= 2.7 {
        let rule = part(&"─".repeat(w.saturating_sub(4)), seg(t, 2.7, 3.4));
        g.put(5, 2, &rule, "f");
    }

    // columns: question, type (wide only), bar, volume
    let qw = if narrow { w.saturating_sub(10) } else { 34 };
    let bar_at: isize = 48;
    let bar = w.saturating_sub(bar_at as usize + 12);
    let head = seg(t, 6.0, 6.5);
    if head > 0.0 && !narrow {
        let k = if head >= 1.0 { "d" } else { "g" };
        g.put(6, 4, "pytanie", k);
        g.put(6, 38, "typ", k);
        g.put(6, bar_at, "wolumen ↓", k);
    }
    // the pointer walks down to the third row and back up to the top one
    let walk = seg(t, 6.3, 7.4);
    let at_row = if walk <= 0.0 { None } else if walk < 0.5 { Some((walk * 2.0 * 2.0).round() as usize) } else { Some(((1.0 - walk) * 2.0 * 2.0).round() as usize) };
    for (i, (q, k, v)) in QUESTIONS.iter().enumerate() {
        let start = 3.3 + i as f64 * 0.38;
        if t <= start {
            continue;
        }
        let r = 7 + i;
        let text = seg(t, start, start + 0.45);
        let grow = ease(seg(t, start + 0.25, start + 0.95));
        let on = at_row == Some(i);
        let hot = i == 0 && t >= 7.0;
        if on {
            g.put(r, 2, "›", "a");
        }
        let qk = if on || hot { "a" } else { "i" };
        g.put(r, 4, &part(&fit(q, qw), text), qk);
        let vs = fmt((*v as f64 * grow).round() as u32);
        if narrow {
            g.put(r, wi - 2 - len(&vs) as isize, &vs, if hot { "a" } else { "d" });
            continue;
        }
        if text >= 1.0 {
            g.put(r, 38, k, "d");
        }
        let fill = ((*v as f64 / 14800.0) * bar as f64 * grow).round() as usize;
        g.put(r, bar_at, &"━".repeat(fill), if i == 0 { "a" } else { "i" });
        g.put(r, bar_at + fill as isize, &"·".repeat(bar.saturating_sub(fill)), "g");
        g.put(r, wi - 2 - len(&vs) as isize, &vs, if i == 0 { "a" } else { "d" });
    }
    let sum = if narrow { "6 z 736 · po wolumenie" } else { "6 z 736 · posortowane po wolumenie · eksport do CSV i Arkuszy" };
    let shown = part(sum, seg(t, 7.4, 8.6));
    g.put(13, 4, &shown, "d");
    g.html()
}

/// A modifier and its two questions: text, volume, whether it is the hot one
type Branch = (&'static str, [(&'static str, u32, bool); 2]);

const LEFT: [Branch; 3] = [
    ("jak", [("jak odkamienić ekspres do kawy", 14800, true), ("jak wybrać ekspres do kawy", 6600, false)]),
    ("czy", [("czy warto kupić ekspres kolbowy", 2900, false), ("czy przelewowy robi dobrą kawę", 880, false)]),
    ("dlaczego", [("dlaczego ekspres nie spienia", 1900, false), ("dlaczego kawa jest kwaśna", 1300, false)]),
];
const RIGHT: [Branch; 3] = [
    ("który", [("który ekspres do kawy do domu", 9900, true), ("który ekspres kolbowy na start", 720, false)]),
    ("gdzie", [("gdzie oddać ekspres do naprawy", 1600, false), ("gdzie kupić ekspres na raty", 590, false)]),
    ("ile", [("ile kosztuje dobry ekspres", 5400, true), ("ile prądu zużywa ekspres", 2400, false)]),
];

/// Length of 01's timeline
pub const MAP_END: f64 = 10.0;

/// Where each of the four steps starts on 01's timeline
const STEPS: [f64; 5] = [0.0, 0.9, 3.7, 6.5, 8.4];

/// Which of the four steps `t` is in, and how far through it
pub fn step(t: f64) -> (usize, f64) {
    for i in 0..4 {
        if t < STEPS[i + 1] || i == 3 {
            return (i + 1, seg(t, STEPS[i], STEPS[i + 1]));
        }
    }
    (4, 1.0)
}

/// The order the twelve questions type in: one per branch, round and round
fn order(side: usize, branch: usize, j: usize) -> usize {
    j * 6 + branch * 2 + side
}

/// 01: the map in keyframes along `t` (0..10): 0–0.9 the topic is typed into
/// its brackets; 0.9–2.4 the lines grow out of it, first sideways then up and
/// down the two trunks; 2.4–3.7 the six modifiers arrive one by one, each
/// line drawn out to it; 3.7–6.5 the twelve questions type themselves out;
/// 6.5–8.4 the volumes count up and the three biggest turn orange; then holds.
pub fn map(t: f64, w: usize) -> String {
    if w < 120 {
        return map_narrow(t, w.max(30));
    }
    let w = 148usize;
    let mut g = Grid::new(w, 15);
    let (tl, tr, rc) = (60isize, 88isize, 104isize);
    let core = "[ ekspres do kawy ]";
    let typed = seg(t, 0.0, 0.9);
    let inner = part("ekspres do kawy", seg(t, 0.15, 0.9));
    let shown = if typed <= 0.0 { String::new() } else { format!("[ {inner:<15} ]") };
    g.put(7, tl + 6, &shown, "b");
    let _ = core;
    // sideways stubs, then the trunks grow away from the middle row
    let side = seg(t, 0.9, 1.4);
    g.put(7, tl + 1, &part("─────", side), "f");
    g.put(7, tl + 25, &part("────", side), "f");
    let reach = (seg(t, 1.3, 2.4) * 6.0).round() as usize;
    for r in 1..=13usize {
        let d = r.abs_diff(7);
        if side <= 0.0 || d > reach {
            continue;
        }
        let (a, b) = match r {
            1 => ("┐", "┌"),
            13 => ("┘", "└"),
            7 => ("┼", "┼"),
            _ => ("│", "│"),
        };
        g.put(r, tl, a, "f");
        g.put(r, tr, b, "f");
    }
    // modifiers, one after another, their line drawn out from the trunk
    for (side_i, list) in [LEFT, RIGHT].iter().enumerate() {
        for (bi, (m, qs)) in list.iter().enumerate() {
            let k = bi * 2 + side_i;
            let a = 2.4 + k as f64 * 0.2;
            let lp = seg(t, a, a + 0.35);
            if lp <= 0.0 {
                continue;
            }
            let r = bi * 6 + 1;
            if side_i == 0 {
                let run = (tl - 45) as usize;
                let n = (run as f64 * lp).round() as usize;
                g.put(r, tl - n as isize, &"─".repeat(n), "f");
                if lp >= 1.0 {
                    let seg_s = format!("─ {m} ");
                    g.put(r, tl - len(&seg_s) as isize - 2, &seg_s, "m");
                }
            } else {
                let run = (rc - tr - 1) as usize;
                let n = (run as f64 * lp).round() as usize;
                g.put(r, tr + 1, &"─".repeat(n), "f");
                if lp >= 1.0 {
                    g.put(r, tr + 3, &format!(" {m} ─"), "m");
                }
            }
            // its two questions
            for (j, (q, v, hot)) in qs.iter().enumerate() {
                let o = order(side_i, bi, j) as f64;
                let qa = 3.7 + o * 0.21;
                let qt = seg(t, qa, qa + 0.4);
                if qt <= 0.0 {
                    continue;
                }
                let row = bi * 6 + j;
                let va = 6.5 + o * 0.12;
                let vt = ease(seg(t, va, va + 0.6));
                let orange = *hot && vt >= 1.0;
                let text = part(q, qt);
                if side_i == 0 {
                    g.put(row, 43 - len(q) as isize, &format!("{text:>width$}", width = len(q)), if orange { "a" } else { "i" });
                    g.put(row, 43, if j == 0 { " ─┐" } else { " ─┴" }, "f");
                    if vt > 0.0 {
                        g.put(row, 0, &format!("{:>6}", fmt((*v as f64 * vt).round() as u32)), if orange { "a" } else { "d" });
                    }
                } else {
                    g.put(row, rc, if j == 0 { "┌─ " } else { "┴─ " }, "f");
                    g.put(row, rc + 3, &text, if orange { "a" } else { "i" });
                    if vt > 0.0 {
                        g.put(row, w as isize - 7, &format!("{:>6}", fmt((*v as f64 * vt).round() as u32)), if orange { "a" } else { "d" });
                    }
                }
            }
        }
    }
    g.html()
}

fn map_narrow(t: f64, w: usize) -> String {
    let mut g = Grid::new(w, 19);
    let inner = part("ekspres do kawy", seg(t, 0.15, 0.9));
    if t > 0.0 {
        g.put(0, 0, &format!("[ {inner:<15} ]"), "b");
    }
    let all: Vec<(usize, usize, &Branch)> = LEFT.iter().zip(RIGHT.iter()).enumerate().flat_map(|(i, (a, b))| [(0, i, a), (1, i, b)]).collect();
    let mut r = 1;
    for (n, (side_i, bi, (m, qs))) in all.iter().enumerate() {
        let k = bi * 2 + side_i;
        let a = 1.0 + k as f64 * 0.4;
        let mp = seg(t, a, a + 0.3);
        if mp <= 0.0 {
            break;
        }
        let last = n + 1 == all.len();
        g.put(r, 0, if last { "└─ " } else { "├─ " }, "f");
        g.put(r, 3, &part(m, mp), "m");
        r += 1;
        for (j, (q, v, hot)) in qs.iter().enumerate() {
            let o = order(*side_i, *bi, j) as f64;
            let qa = 3.7 + o * 0.21;
            let qt = seg(t, qa, qa + 0.4);
            if qt <= 0.0 {
                continue;
            }
            let va = 6.5 + o * 0.12;
            let vt = ease(seg(t, va, va + 0.6));
            let orange = *hot && vt >= 1.0;
            g.put(r, 0, if last { "   " } else { "│  " }, "f");
            g.put(r, 3, if j == 0 { "├ " } else { "└ " }, "f");
            let vs = fmt(*v);
            let room = w.saturating_sub(6 + len(&vs));
            g.put(r, 5, &part(&fit(q, room), qt), if orange { "a" } else { "i" });
            if vt > 0.0 {
                let shown = fmt((*v as f64 * vt).round() as u32);
                g.put(r, (w - len(&shown)) as isize, &shown, if orange { "a" } else { "d" });
            }
            r += 1;
        }
    }
    g.html()
}

/// What each step gives you, two short lines under its name
const GAINS: [[&str; 2]; 4] = [
    ["Jedno hasło wystarczy,", "bez listy słów."],
    ["Widzisz, jak ludzie", "naprawdę pytają."],
    ["Prawdziwe zapytania,", "nie wymyślone frazy."],
    ["Wiesz, co pisać", "najpierw."],
];

/// A step's gain as typed so far: the two lines, whether the typing is done
fn gain(i: usize, share: f64) -> ([String; 2], bool) {
    let [a, b] = GAINS[i];
    let total = len(a) + len(b);
    let n = (total as f64 * share.clamp(0.0, 1.0)).round() as usize;
    let first: String = a.chars().take(n).collect();
    let second: String = b.chars().take(n.saturating_sub(len(a))).collect();
    ([first, second], n >= total)
}

/// The steps under the map and the count. The active step's rule fills as
/// the step plays out and its gain types itself in underneath; a finished
/// step keeps its gain, greyed; the count runs while questions and volumes come.
pub fn steps(t: f64, w: usize) -> String {
    let (st, local) = step(t);
    let names = ["01 wpisz temat", "02 modyfikatory", "03 pytania", "04 wolumen"];
    // typing finishes at 70% of the step, so the line rests before the next
    let typed = (local / 0.7).min(1.0);
    let cnt = ease(seg(t, 3.7, 8.4)) * 1284.0;
    let cs = fmt(cnt.round() as u32);
    if w < 120 {
        let w = w.max(30);
        let mut g = Grid::new(w, 5);
        let fill = (w as f64 * ((st - 1) as f64 + local) / 4.0).round() as usize;
        g.put(0, 0, &"━".repeat(fill), "a");
        g.put(0, fill as isize, &"─".repeat(w - fill.min(w)), "g");
        let n = names[st - 1];
        g.put(1, 0, &format!("{} / 04", &n[..2]), "a");
        g.put(2, 0, &n[3..], "b");
        g.put(2, (w - len(&cs) - 7) as isize, &cs, "b");
        g.put(2, (w - 6) as isize, " pytań", "d");
        let ([a, b], done) = gain(st - 1, typed);
        g.put(3, 0, &a, "m");
        g.put(4, 0, &b, "m");
        if !done {
            let (r, c) = if b.is_empty() { (3, len(&a)) } else { (4, len(&b)) };
            g.put(r, c as isize, "▏", "a");
        }
        return g.html();
    }
    let w = 148usize;
    let mut g = Grid::new(w, 5);
    for (i, nm) in names.iter().enumerate() {
        let c = (i * 26) as isize;
        let done = i + 1 < st;
        let on = i + 1 == st;
        let fill = if done { 22 } else if on { (22.0 * local).round() as usize } else { 0 };
        g.put(0, c, &"━".repeat(fill), if on { "a" } else { "i" });
        g.put(0, c + fill as isize, &"─".repeat(22 - fill), "g");
        g.put(1, c, nm, if on { "b" } else if done { "m" } else { "d" });
        // the gain, under the name: typed while the step plays, kept after
        if done || on {
            let ([a, b], full) = gain(i, if done { 1.0 } else { typed });
            let k = if on { "i" } else { "d" };
            g.put(3, c, &a, k);
            g.put(4, c, &b, k);
            if on && !full {
                let (r, col) = if b.is_empty() { (3, len(&a)) } else { (4, len(&b)) };
                g.put(r, c + col as isize, "▏", "a");
            }
        }
    }
    let tail = " znalezione pytania";
    let at = (w - len(&cs) - len(tail)) as isize;
    g.put(1, at, &cs, "b");
    g.put(1, at + len(&cs) as isize, tail, "d");
    g.html()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_escapes_and_groups_runs() {
        let mut g = Grid::new(10, 1);
        g.put(0, 0, "a<b", "x");
        g.put(0, 4, "cd", "");
        assert_eq!(g.html(), "<span class=\"x\">a&lt;b</span> cd");
    }

    #[test]
    fn the_app_plays_its_keyframes() {
        let start = app(0.0, 104, 0.0);
        assert!(!start.contains("ekspres"));
        assert!(app(1.3, 104, 0.0).contains("eksp"));
        assert!(app(2.4, 104, 0.0).contains("class=\"ap\""));
        assert!(app(3.0, 104, 0.0).contains("szukam pytań"));
        let done = app(APP_END, 104, 0.0);
        assert!(done.contains("736"));
        assert!(done.contains("gdzie oddać ekspres do naprawy"));
        assert!(done.contains("wolumen ↓"));
        assert!(done.contains("eksport do CSV"));
        // narrow keeps every question and its volume, drops the bars
        let small = app(APP_END, 44, 0.0);
        assert!(small.contains("14\u{a0}800"));
        assert!(!small.contains('━'));
    }

    #[test]
    fn the_map_grows_in_order() {
        assert!(!map(0.5, 148).contains('┼'));
        assert!(map(2.4, 148).contains('┼'));
        assert!(!map(2.4, 148).contains(" jak "));
        assert!(map(3.6, 148).contains(" jak "));
        assert!(!map(3.6, 148).contains("odkamienić"));
        assert!(map(6.4, 148).contains("jak odkamienić ekspres do kawy"));
        assert!(!map(6.4, 148).contains("14\u{a0}800"));
        assert!(map(MAP_END, 148).contains("14\u{a0}800"));
        assert!(map(MAP_END, 40).contains("└─ "));
        assert_eq!(step(0.0).0, 1);
        assert_eq!(step(5.0).0, 3);
        assert!(steps(MAP_END, 148).contains("1284"));
        // a step's gain types in while it plays and stays once it is done
        assert!(!steps(0.05, 148).contains("bez listy"));
        assert!(steps(0.8, 148).contains("bez listy słów."));
        let mid = steps(5.0, 148);
        assert!(mid.contains("naprawdę pytają."));
        assert!(!mid.contains("najpierw"));
        assert!(steps(MAP_END, 148).contains("najpierw."));
        assert!(steps(MAP_END, 40).contains("najpierw."));
    }
}
