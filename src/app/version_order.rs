//! Tag names as versions: which is newer, and the version after the newest one in the
//! repository's own style. Pure; used by the left panel, "Create tag" and `tag list`.

use std::cmp::Ordering;

/// A tag name read as a version: `app-v1.10.0-rc.2` is `app-v`, `[1, 10, 0]`, `-rc.2`.
struct Version<'a> {
    prefix: &'a str,
    /// The dotted numbers as written, so `2026.09` keeps its zero.
    numbers: Vec<&'a str>,
    /// What follows: a pre-release (`-rc.1`, `b2`), build metadata (`+5`) or nothing.
    rest: &'a str,
}

/// The dotted numbers `s` starts with, and how long they are together.
fn dotted(s: &str) -> (Vec<&str>, usize) {
    let mut numbers = Vec::new();
    let mut at = 0;
    loop {
        let digits = s[at..].bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            // "1." with no number after the dot: the dot belongs to the rest.
            return (numbers, at.saturating_sub(1));
        }
        numbers.push(&s[at..at + digits]);
        at += digits;
        if !s[at..].starts_with('.') {
            return (numbers, at);
        }
        at += 1;
    }
}

impl<'a> Version<'a> {
    /// The version in `name`: numbers after a `v` win, then dotted ones, then a lone number.
    fn read(name: &'a str) -> Option<Self> {
        let bytes = name.as_bytes();
        let word = |i: usize| bytes[i].is_ascii_alphanumeric();
        let mut best: Option<(u8, Self)> = None;
        for i in 0..bytes.len() {
            if !bytes[i].is_ascii_digit() {
                continue;
            }
            let after_v =
                i > 0 && bytes[i - 1].eq_ignore_ascii_case(&b'v') && (i < 2 || !word(i - 2));
            // A digit inside a word or a run of numbers does not start one.
            if !after_v && i > 0 && (word(i - 1) || bytes[i - 1] == b'.') {
                continue;
            }
            let (numbers, len) = dotted(&name[i..]);
            let rank = match (after_v, numbers.len()) {
                (true, _) => 2,
                (false, 2..) => 1,
                _ => 0,
            };
            if best.as_ref().is_none_or(|(r, _)| rank > *r) {
                let found = Self {
                    prefix: &name[..i],
                    numbers,
                    rest: &name[i + len..],
                };
                best = Some((rank, found));
            }
        }
        best.map(|(_, v)| v)
    }

    /// The series it belongs to: `v1.0` and `1.0` are one, `app-v1.0` another.
    fn series(&self) -> &'a str {
        self.prefix.strip_suffix(['v', 'V']).unwrap_or(self.prefix)
    }

    /// Its pre-release part, without build metadata.
    fn pre(&self) -> &'a str {
        self.rest.split('+').next().unwrap_or_default()
    }

    fn cmp(&self, other: &Self) -> Ordering {
        let longest = self.numbers.len().max(other.numbers.len());
        let at = |v: &Self, i: usize| v.numbers.get(i).copied().unwrap_or("0").to_string();
        (0..longest)
            .map(|i| number(&at(self, i), &at(other, i)))
            .find(|o| o.is_ne())
            .unwrap_or_else(|| match (self.pre(), other.pre()) {
                ("", "") => Ordering::Equal,
                // A pre-release comes before its release.
                ("", _) => Ordering::Greater,
                (_, "") => Ordering::Less,
                (a, b) => natural(a, b),
            })
    }
}

/// Two runs of digits by value, whatever their length.
fn number(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.trim_start_matches('0'), b.trim_start_matches('0'));
    a.len().cmp(&b.len()).then_with(|| a.cmp(b))
}

/// Text with its numbers compared by value: `rc.9` before `rc.10`.
fn natural(a: &str, b: &str) -> Ordering {
    let run = |s: &str| {
        let digit = s.starts_with(|c: char| c.is_ascii_digit());
        s.find(|c: char| c.is_ascii_digit() != digit)
            .unwrap_or(s.len())
    };
    let (mut a, mut b) = (a, b);
    while !a.is_empty() && !b.is_empty() {
        let ((x, rest_a), (y, rest_b)) = (a.split_at(run(a)), b.split_at(run(b)));
        let digits = |s: &str| s.starts_with(|c: char| c.is_ascii_digit());
        let order = if digits(x) && digits(y) {
            number(x, y)
        } else {
            x.cmp(y)
        };
        if order.is_ne() {
            return order;
        }
        (a, b) = (rest_a, rest_b);
    }
    a.len().cmp(&b.len())
}

/// The order tags are listed in: each series together, its newest version first, then the names
/// that are no version, by name.
pub fn newest_first(a: &str, b: &str) -> Ordering {
    match (Version::read(a), Version::read(b)) {
        (Some(x), Some(y)) => x
            .series()
            .cmp(y.series())
            .then_with(|| y.cmp(&x))
            .then_with(|| a.cmp(b)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => a.cmp(b),
    }
}

/// `digits` plus one, as wide as it was written (`09` gives `10`, `009` gives `010`).
fn plus_one(digits: &str) -> Option<String> {
    let next = digits.parse::<u64>().ok()?.checked_add(1)?;
    Some(format!("{next:0width$}", width = digits.len()))
}

/// The version after the newest of `tags`, written as that one is: `v1.4.2` gives `v1.4.3`,
/// `v2.0.0-rc.1` gives `v2.0.0-rc.2`, `v2.0.0-beta` gives `v2.0.0`. The series with the most
/// tags is the repository's own. `None` with no version to go by, or a date (`2026-12-22`).
pub fn next(tags: &[&str]) -> Option<String> {
    let read: Vec<Version> = tags.iter().filter_map(|t| Version::read(t)).collect();
    let size = |v: &Version| read.iter().filter(|o| o.series() == v.series()).count();
    let most = read.iter().map(size).max()?;
    let newest = read
        .iter()
        .filter(|v| size(v) == most)
        .max_by(|a, b| a.cmp(b).then_with(|| b.series().cmp(a.series())))?;
    let pre = newest.pre();
    let numbers = newest.numbers.join(".");
    if pre.is_empty() {
        let (last, first) = newest.numbers.split_last()?;
        let mut parts: Vec<String> = first.iter().map(|n| n.to_string()).collect();
        parts.push(plus_one(last)?);
        return Some(format!("{}{}", newest.prefix, parts.join(".")));
    }
    let mut start = pre.chars();
    if start.next().is_some_and(|c| !c.is_alphabetic())
        && start.next().is_some_and(|c| c.is_ascii_digit())
    {
        return None; // A date, or a number that is no pre-release word.
    }
    let text = pre.trim_end_matches(|c: char| c.is_ascii_digit());
    if text.len() == pre.len() {
        return Some(format!("{}{numbers}", newest.prefix));
    }
    let count = plus_one(&pre[text.len()..])?;
    Some(format!("{}{numbers}{text}{count}", newest.prefix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(tags: &[&str]) -> Vec<String> {
        let mut t: Vec<String> = tags.iter().map(|s| s.to_string()).collect();
        t.sort_by(|a, b| newest_first(a, b));
        t
    }

    #[test]
    fn versions_sort_by_value_newest_first() {
        assert_eq!(
            sorted(&[
                "v0.9",
                "v0.10",
                "v0.1",
                "v1.0.0-rc.9",
                "v1.0.0",
                "v1.0.0-rc.10"
            ]),
            [
                "v1.0.0",
                "v1.0.0-rc.10",
                "v1.0.0-rc.9",
                "v0.10",
                "v0.9",
                "v0.1"
            ]
        );
        assert_eq!(
            sorted(&["1.0b2", "1.0", "v1.1", "1.0-alpha", "1.0-alpha.1"]),
            ["v1.1", "1.0", "1.0b2", "1.0-alpha.1", "1.0-alpha"]
        );
    }

    #[test]
    fn series_stay_together_and_other_names_come_last() {
        assert_eq!(
            sorted(&["nightly", "web-v1.0", "app-v1.9", "latest", "app-v1.10"]),
            ["app-v1.10", "app-v1.9", "web-v1.0", "latest", "nightly"]
        );
        assert_eq!(
            sorted(&["2026-02-01", "2026-12-22", "2026-10-03"]),
            ["2026-12-22", "2026-10-03", "2026-02-01"]
        );
    }

    #[test]
    fn the_order_is_total_over_odd_names() {
        let odd = [
            "",
            "v",
            "1.",
            "v1..2",
            "é1",
            "1é",
            "1\u{2013}2",
            "0",
            "00",
            "v1.0+b",
            "v1.0",
            "x-1",
            "-",
        ];
        for a in odd {
            assert_eq!(newest_first(a, a), Ordering::Equal, "{a:?}");
            for b in odd {
                assert_eq!(
                    newest_first(a, b),
                    newest_first(b, a).reverse(),
                    "{a:?} {b:?}"
                );
            }
            let _ = next(&[a]);
        }
    }

    #[test]
    fn the_next_version_keeps_the_repository_s_style() {
        for (tags, want) in [
            (&["v0.1.5", "v0.1.10", "v0.1.9"][..], Some("v0.1.11")),
            (&["1.4", "1.3"], Some("1.5")),
            (&["release-7"], Some("release-8")),
            (&["2026.08", "2026.09"], Some("2026.10")),
            (&["v2.0.0-rc.1", "v1.9.0"], Some("v2.0.0-rc.2")),
            (&["v2.0.0-rc.1", "v2.0.0"], Some("v2.0.1")),
            (&["v2.0.0-beta"], Some("v2.0.0")),
            (&["v1.2.3+build.5"], Some("v1.2.4")),
            (&["web-v9.0", "app-v1.0", "app-v1.1"], Some("app-v1.2")),
            (&["2026-12-22"], None),
            (&["latest"], None),
            (&[], None),
        ] {
            assert_eq!(next(tags).as_deref(), want, "{tags:?}");
        }
    }
}
