//! Fuzzy matching for the command palette and the repository switcher: every typed character must
//! appear in order; matches at word starts, in a run, and early in the text rank higher.

/// The score of `text` for `query` (higher is better), or `None` when it does not match. An empty
/// query matches everything with score 0. Case is ignored.
pub fn score(query: &str, text: &str) -> Option<i32> {
    let q: Vec<char> = query
        .chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = text.chars().collect();
    let lower: Vec<char> = t
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    // Best alignment by dynamic programming: best[i] is the best score with the current query
    // character matched at text position i (a greedy first match would miss "Stage all" for "sa").
    let base = |i: usize| {
        let word_start = i == 0
            || !t[i - 1].is_alphanumeric()
            || (t[i].is_uppercase() && t[i - 1].is_lowercase());
        1 + if word_start { 8 } else { 0 } + if i == 0 { 4 } else { 0 }
    };
    let none = i32::MIN;
    let mut best: Vec<i32> = (0..lower.len())
        .map(|i| if lower[i] == q[0] { base(i) } else { none })
        .collect();
    for qc in &q[1..] {
        let mut next = vec![none; lower.len()];
        for i in 0..lower.len() {
            if lower[i] != *qc {
                continue;
            }
            let mut b = none;
            for (p, &sc) in best.iter().enumerate().take(i) {
                if sc != none {
                    let run = if p + 1 == i { 5 } else { 0 };
                    b = b.max(sc + run);
                }
            }
            if b != none {
                next[i] = b + base(i);
            }
        }
        best = next;
    }
    let total = *best.iter().max()?;
    if total == none {
        return None;
    }
    // Shorter texts win ties: "Push" before "Push tag".
    Some(total * 4 - t.len() as i32)
}

/// Indexes of `items` matching `query`, best first; equal scores keep their order.
pub fn rank<'a>(query: &str, items: impl IntoIterator<Item = &'a str>) -> Vec<usize> {
    let mut scored: Vec<(usize, i32)> = items
        .into_iter()
        .enumerate()
        .filter_map(|(i, t)| score(query, t).map(|s| (i, s)))
        .collect();
    scored.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    scored.into_iter().map(|(i, _)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_in_order_match_and_others_do_not() {
        assert!(score("psh", "Push").is_some());
        assert!(score("hsp", "Push").is_none());
        assert!(score("", "anything") == Some(0));
        assert!(score("PUSH", "push").is_some());
    }

    #[test]
    fn word_starts_and_runs_rank_first() {
        let items = [
            "Show command log",
            "Stage all changes",
            "Search commits",
            "Open settings",
            "Unstage all",
        ];
        // "sa" is the initials of "Stage all": that wins over letters scattered elsewhere.
        assert_eq!(rank("sa", items)[0], 1);
        // A run at the start of a word beats the same letters apart.
        assert_eq!(rank("sea", items)[0], 2);
        assert_eq!(rank("settings", items), vec![3]);
        // Ties keep the given order; non-matches are dropped.
        assert_eq!(rank("zzz", items), Vec::<usize>::new());
        assert_eq!(rank("", items), vec![0, 1, 2, 3, 4]);
    }

    #[test]
    fn shorter_text_wins_a_tie() {
        assert_eq!(rank("push", ["Push tag", "Push"]), vec![1, 0]);
    }
}
