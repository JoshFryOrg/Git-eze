//! Lane layout for the commit graph: a pure function from commits in topological order (child before
//! parent) to rows of lines. It keeps its lane state between calls so pages continue seamlessly.
//!
//! Each row is drawn in two halves. `top` lines run from a lane at the row's top edge to a lane at its
//! middle; `bottom` lines run from the middle to the bottom edge. The commit's dot sits at
//! (`column`, middle).
//!
//! A pinned branch ("Pin to left", D9) keeps lane 0: from its tip, every commit on its first-parent
//! chain is drawn in lane 0, and no other line takes that lane while the chain lasts.
//!
//! Colours are part of the layout: a lane gets a colour (an index into the theme's lane palette,
//! [`COLORS`] of them) when a new line starts in it, keeps it while the line lasts, across pages,
//! and a new line takes the next colour not already on screen. The pinned chain is always colour 0.

/// How many lane colours the palette has.
pub const COLORS: u8 = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub column: usize,
    /// (lane at top edge, lane at middle).
    pub top: Vec<(usize, usize)>,
    /// (lane at middle, lane at bottom edge).
    pub bottom: Vec<(usize, usize)>,
    /// Lanes in use across this row, for sizing the graph column.
    pub width: usize,
    /// The commit's colour (its lane's), an index below [`COLORS`].
    pub color: u8,
    /// The colour of each line in `top`, in the same order.
    pub top_colors: Vec<u8>,
    /// The colour of each line in `bottom`, in the same order.
    pub bottom_colors: Vec<u8>,
    /// Which lines in `top` are drawn dashed (a stash's, down to the commit it was made on), in
    /// the same order.
    pub top_dashed: Vec<bool>,
    /// The same for `bottom`.
    pub bottom_dashed: Vec<bool>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    /// Which commit each lane is waiting for; `None` is a free lane.
    lanes: Vec<Option<String>>,
    /// The next commit on the pinned branch's first-parent chain (its tip until the tip is laid
    /// out); `None` without a pin or once the chain has reached its root. Lane 0 is reserved
    /// while it is set.
    pin: Option<String>,
    /// Each lane's colour, alongside `lanes` (meaningful while the lane is waiting).
    colors: Vec<u8>,
    /// Where the search for the next new line's colour starts.
    next_color: u8,
    /// The commits stashes are kept in, whose lines are dashed.
    stashes: Vec<String>,
    /// Whether each lane carries a stash's line, alongside `lanes`.
    dashed: Vec<bool>,
}

impl Layout {
    pub fn new() -> Self {
        Self::default()
    }

    /// A layout that keeps lane 0 for the first-parent chain starting at commit `tip`.
    pub fn pinned(tip: Option<String>) -> Self {
        Self {
            pin: tip,
            ..Self::default()
        }
    }

    /// Draws the lines of these commits dashed (each a stash).
    pub fn with_stashes(mut self, stashes: Vec<String>) -> Self {
        self.stashes = stashes;
        self
    }

    /// The commits whose lines are dashed.
    pub fn stashes(&self) -> &[String] {
        &self.stashes
    }

    /// The first lane other lines may take: 1 while lane 0 is kept for the pinned chain.
    fn first_free(&self) -> usize {
        usize::from(self.pin.is_some())
    }

    /// Lays out the next commits. `commits` yields (id, parent ids).
    pub fn push<'a, I>(&mut self, commits: I) -> Vec<Row>
    where
        I: IntoIterator<Item = (&'a str, &'a [String])>,
    {
        commits
            .into_iter()
            .map(|(id, parents)| self.row(id, parents))
            .collect()
    }

    fn row(&mut self, id: &str, parents: &[String]) -> Row {
        let mut top = Vec::new();
        let waiting: Vec<usize> = self
            .lanes
            .iter()
            .enumerate()
            .filter(|(_, l)| l.as_deref() == Some(id))
            .map(|(i, _)| i)
            .collect();

        let on_pin = self.pin.as_deref() == Some(id);
        let column = self.column_for(id, parents, &waiting);
        let color = if on_pin {
            0
        } else if waiting.contains(&column) {
            self.colors[column]
        } else {
            self.new_color()
        };
        if on_pin {
            self.pin = parents.first().cloned();
            if self.lanes.is_empty() {
                self.lanes.push(None);
                self.colors.push(0);
                self.dashed.push(false);
            }
        }
        // Lanes passing straight through, and lanes converging on this commit.
        let mut top_colors = Vec::new();
        let mut top_dashed = Vec::new();
        for (i, lane) in self.lanes.iter().enumerate() {
            match lane {
                Some(want) if want == id => top.push((i, column)),
                Some(_) => top.push((i, i)),
                None => continue,
            }
            top_colors.push(self.colors[i]);
            top_dashed.push(self.dashed[i]);
        }
        for &i in &waiting {
            self.lanes[i] = None;
        }

        // Parents: the first continues this column; others join a lane already waiting for them or
        // take a new one.
        // Lanes that pass through this row from above keep going.
        let through: Vec<usize> = (0..self.lanes.len())
            .filter(|&i| self.lanes[i].is_some())
            .collect();
        let stash = self.stashes.iter().any(|s| s == id);
        let mut edges: Vec<usize> = Vec::new();
        for (n, parent) in parents.iter().enumerate() {
            let existing = self
                .lanes
                .iter()
                .position(|l| l.as_deref() == Some(parent.as_str()));
            let lane = match (n, existing) {
                // The first parent runs down this commit's own lane all the way to the parent,
                // even when another lane waits for it too (maintainer, 2026-12-18, for a lane on
                // the right). Joining any earlier would turn the line in at a commit it does not
                // come from.
                (0, _) => {
                    self.set(column, parent, color, stash);
                    column
                }
                (_, Some(l)) => {
                    // A merge's line joining a stash's lane makes it a branch's line from here.
                    self.dashed[l] = false;
                    l
                }
                (_, None) => {
                    let l = self.free_lane();
                    let c = self.new_color();
                    self.set(l, parent, c, false);
                    l
                }
            };
            if !edges.contains(&lane) {
                edges.push(lane);
            }
        }
        // A line into a parent's lane wears that lane's colour; one moving across keeps its own.
        let mut bottom: Vec<(usize, usize)> = edges.iter().map(|&l| (column, l)).collect();
        let mut bottom_colors: Vec<u8> = edges.iter().map(|&l| self.colors[l]).collect();
        for i in through {
            if !bottom.contains(&(i, i)) {
                bottom.push((i, i));
                bottom_colors.push(self.colors[i]);
            }
        }
        let bottom_dashed = bottom.iter().map(|&(_, b)| self.dashed[b]).collect();

        while matches!(self.lanes.last(), Some(None)) {
            self.lanes.pop();
            self.colors.pop();
            self.dashed.pop();
        }
        let width = top
            .iter()
            .chain(bottom.iter())
            .flat_map(|&(a, b)| [a, b])
            .chain([column])
            .max()
            .map_or(1, |m| m + 1);
        // Each column wears one colour from top to bottom, whichever branch runs in it
        // (maintainer, 2026-12-18, replacing one colour per branch): a line takes the colour of
        // the column it runs down, and a line turning across takes its far column's.
        let _ = (color, top_colors, bottom_colors);
        let lane = |l: usize| (l % COLORS as usize) as u8;
        Row {
            column,
            top_colors: top.iter().map(|&(a, _)| lane(a)).collect(),
            bottom_colors: bottom.iter().map(|&(_, b)| lane(b)).collect(),
            top_dashed,
            bottom_dashed,
            color: lane(column),
            top,
            bottom,
            width,
        }
    }

    /// The colour for a line starting now: the next one in turn that no waiting lane wears (any
    /// one in turn when all are worn). Colour 0 stays with the pinned chain while it lasts.
    fn new_color(&mut self) -> u8 {
        let worn: Vec<u8> = self
            .lanes
            .iter()
            .zip(&self.colors)
            .filter(|(l, _)| l.is_some())
            .map(|(_, c)| *c)
            .collect();
        let reserved = |c: u8| c == 0 && self.pin.is_some();
        let pick = (0..COLORS)
            .map(|k| (self.next_color + k) % COLORS)
            .find(|c| !worn.contains(c) && !reserved(*c))
            .unwrap_or(self.next_color % COLORS);
        self.next_color = (pick + 1) % COLORS;
        pick
    }

    fn free_lane(&mut self) -> usize {
        let start = self.first_free();
        if self.lanes.len() < start {
            self.lanes.resize(start, None);
            self.colors.resize(start, 0);
            self.dashed.resize(start, false);
        }
        match self.lanes.iter().skip(start).position(Option::is_none) {
            Some(i) => i + start,
            None => {
                self.lanes.push(None);
                self.colors.push(0);
                self.dashed.push(false);
                self.lanes.len() - 1
            }
        }
    }

    /// The lane commit `id` is drawn in, given the lanes `waiting` for it.
    fn column_for(&mut self, id: &str, parents: &[String], waiting: &[usize]) -> usize {
        if self.pin.as_deref() == Some(id) {
            return 0;
        }
        // Where a stash's line and a branch's meet, the branch goes straight on and the stash
        // turns in, whichever is further left.
        let own = waiting
            .iter()
            .find(|&&l| !self.dashed[l])
            .or(waiting.first());
        match own {
            // Only stashes wait for this commit: it takes the lane left free beside them.
            Some(&c) if self.dashed[c] => self.free_before(c).unwrap_or(c),
            Some(&c) => c,
            None if self.stashes.iter().any(|s| s == id) => self.stash_lane(parents),
            None => self.free_lane(),
        }
    }

    /// The leftmost lane before `lane` that nothing runs in.
    fn free_before(&self, lane: usize) -> Option<usize> {
        (self.first_free()..lane).find(|&i| self.lanes[i].is_none())
    }

    /// The lane for a stash made on `parents`' first. While no branch's line runs down to that
    /// commit yet, the leftmost free lane is left for it, so the stash sits beside the branch and
    /// never on top of it like one of its commits.
    fn stash_lane(&mut self, parents: &[String]) -> usize {
        let left = self.free_lane();
        let base = parents.first();
        let base_has_a_lane = (base.is_some() && self.pin.as_ref() == base)
            || (self.lanes.iter().zip(&self.dashed)).any(|(l, d)| l.as_ref() == base && !d);
        if base_has_a_lane {
            return left;
        }
        (left + 1..self.lanes.len())
            .find(|&i| self.lanes[i].is_none())
            .unwrap_or(self.lanes.len().max(left + 1))
    }

    fn set(&mut self, lane: usize, id: &str, color: u8, dashed: bool) {
        if lane >= self.lanes.len() {
            self.lanes.resize(lane + 1, None);
            self.colors.resize(lane + 1, 0);
            self.dashed.resize(lane + 1, false);
        }
        self.lanes[lane] = Some(id.to_string());
        self.colors[lane] = color;
        self.dashed[lane] = dashed;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lay(commits: &[(&str, &[&str])]) -> Vec<Row> {
        let owned: Vec<(String, Vec<String>)> = commits
            .iter()
            .map(|(id, ps)| (id.to_string(), ps.iter().map(|p| p.to_string()).collect()))
            .collect();
        Layout::new().push(owned.iter().map(|(id, ps)| (id.as_str(), ps.as_slice())))
    }

    #[test]
    fn linear_history_stays_in_one_lane() {
        let rows = lay(&[("c", &["b"]), ("b", &["a"]), ("a", &[])]);
        assert!(rows.iter().all(|r| r.column == 0 && r.width == 1));
        assert_eq!(rows[0].top, vec![]);
        assert_eq!(rows[0].bottom, vec![(0, 0)]);
        assert_eq!(rows[1].top, vec![(0, 0)]);
        assert_eq!(rows[2].bottom, vec![], "root ends its lane");
    }

    #[test]
    fn merge_opens_a_lane_and_it_closes_at_the_fork() {
        // m merges s into main; s and b both come from a.
        let rows = lay(&[("m", &["b", "s"]), ("s", &["a"]), ("b", &["a"]), ("a", &[])]);
        assert_eq!(rows[0].bottom, vec![(0, 0), (0, 1)]);
        assert_eq!(rows[1].column, 1);
        assert_eq!(rows[1].top, vec![(0, 0), (1, 1)]);
        assert_eq!(rows[1].bottom, vec![(1, 1), (0, 0)]);
        // b's parent a is already awaited in lane 1: that lane runs on, and joins at a, not at b.
        assert_eq!(rows[2].column, 0);
        assert_eq!(rows[2].bottom, vec![(0, 0), (1, 1)]);
        assert_eq!(rows[3].column, 0);
        assert_eq!(rows[3].top, vec![(0, 0), (1, 0)]);
    }

    #[test]
    fn two_branch_tips_get_separate_lanes() {
        let rows = lay(&[("x", &["a"]), ("y", &["a"]), ("a", &[])]);
        assert_eq!(rows[0].column, 0);
        assert_eq!(rows[1].column, 1);
        // y keeps its own lane down to a, where the two meet (maintainer, 2026-12-18).
        assert_eq!(rows[1].top, vec![(0, 0)]);
        assert_eq!(rows[1].bottom, vec![(1, 1), (0, 0)]);
        assert_eq!(rows[2].top, vec![(0, 0), (1, 0)]);
    }

    fn lay_stashed(commits: &[(&str, &[&str])], stashes: &[&str]) -> Vec<Row> {
        let mut l = Layout::new().with_stashes(stashes.iter().map(|s| s.to_string()).collect());
        commits
            .iter()
            .flat_map(|(id, ps)| {
                let ps: Vec<String> = ps.iter().map(|p| p.to_string()).collect();
                l.push([(*id, ps.as_slice())])
            })
            .collect()
    }

    #[test]
    fn a_stashs_line_is_dashed_down_to_the_commit_it_was_made_on() {
        // s is a stash made on a; c and b are commits above a, then a goes on to r.
        let rows = lay_stashed(
            &[
                ("s", &["a"]),
                ("c", &["b"]),
                ("b", &["a"]),
                ("a", &["r"]),
                ("r", &[]),
            ],
            &["s"],
        );
        assert_eq!(rows[0].column, 1, "the left lane is left for the branch");
        assert_eq!(rows[0].bottom_dashed, [true]);
        assert_eq!(rows[1].column, 0);
        assert_eq!(rows[1].top, [(1, 1)]);
        assert_eq!(rows[1].top_dashed, [true]);
        assert_eq!(rows[1].bottom, [(0, 0), (1, 1)]);
        assert_eq!(rows[1].bottom_dashed, [false, true]);
        // Both lines meet at a: the stash's turns in, dashed, and the branch's goes straight on.
        assert_eq!(rows[3].top, [(0, 0), (1, 0)]);
        assert_eq!(rows[3].top_dashed, [false, true]);
        assert_eq!(rows[3].bottom_dashed, [false]);
        assert_eq!(rows[4].top_dashed, [false]);
    }

    /// Drawn in the branch's own lane, a stash made on its newest commit looked like a commit on
    /// top of it and pushed the uncommitted changes aside.
    #[test]
    fn stashes_on_a_branchs_newest_commit_sit_beside_it() {
        let rows = lay_stashed(
            &[("s2", &["a"]), ("s1", &["a"]), ("a", &["r"]), ("r", &[])],
            &["s1", "s2"],
        );
        let columns: Vec<usize> = rows.iter().map(|r| r.column).collect();
        assert_eq!(columns, [1, 2, 0, 0]);
        assert_eq!(rows[2].top, [(1, 0), (2, 0)]);
        assert_eq!(rows[2].top_dashed, [true, true]);
        assert_eq!(rows[2].bottom, [(0, 0)]);
        assert_eq!(rows[2].bottom_dashed, [false]);
        assert_eq!(rows[3].width, 1);
    }

    #[test]
    fn a_merge_joining_a_stashs_lane_makes_it_solid() {
        // m merges a, which the stash s already waits for in lane 1.
        let rows = lay_stashed(
            &[("s", &["a"]), ("m", &["b", "a"]), ("a", &["b"]), ("b", &[])],
            &["s"],
        );
        assert_eq!(rows[1].top_dashed, [true]);
        assert!(rows[1].bottom.contains(&(0, 1)));
        assert!(rows[1].bottom_dashed.iter().all(|d| !d));
        assert!(rows[2].top_dashed.iter().all(|d| !d));
    }

    #[test]
    fn a_line_turns_in_only_at_the_commit_it_comes_from() {
        // s forks from a; d and b continue the pinned lane above a.
        let all: &[(&str, &[&str])] = &[
            ("s", &["a"]),
            ("d", &["b"]),
            ("b", &["a"]),
            ("a", &["r"]),
            ("r", &[]),
        ];
        let rows = lay_pinned(all, "d", 2);
        let turns = |r: &Row| r.top.iter().chain(&r.bottom).any(|(a, b)| a != b);
        let at: Vec<usize> = (0..rows.len()).filter(|&i| turns(&rows[i])).collect();
        assert_eq!(at, [3], "only at a");
    }

    #[test]
    fn octopus_merge_fans_out() {
        let rows = lay(&[("o", &["a", "b", "c"]), ("a", &[]), ("b", &[]), ("c", &[])]);
        assert_eq!(rows[0].bottom, vec![(0, 0), (0, 1), (0, 2)]);
        assert_eq!(rows[0].width, 3);
        assert_eq!(rows[3].column, 2);
    }

    #[test]
    fn every_column_keeps_one_colour() {
        // m merges s into main; s and b both come from a.
        let rows = lay(&[("m", &["b", "s"]), ("s", &["a"]), ("b", &["a"]), ("a", &[])]);
        for r in &rows {
            assert_eq!(r.color as usize, r.column % COLORS as usize);
            assert_eq!(r.top.len(), r.top_colors.len());
            assert_eq!(r.bottom.len(), r.bottom_colors.len());
            for (&(a, _), &c) in r.top.iter().zip(&r.top_colors) {
                assert_eq!(c as usize, a, "a line wears its column's colour");
            }
        }
        assert_eq!(rows[0].bottom_colors, vec![0, 1]);
    }

    #[test]
    fn colours_stay_the_same_across_page_boundaries() {
        let all: Vec<(String, Vec<String>)> = (0..40)
            .map(|i| {
                let parents = match i % 7 {
                    0 if i + 3 < 40 => vec![format!("c{}", i + 1), format!("c{}", i + 3)],
                    _ if i + 1 < 40 => vec![format!("c{}", i + 1)],
                    _ => vec![],
                };
                (format!("c{i}"), parents)
            })
            .collect();
        let whole = Layout::new().push(all.iter().map(|(i, p)| (i.as_str(), p.as_slice())));
        for page in [1, 3, 7, 13] {
            let mut l = Layout::new();
            let paged: Vec<Row> = all
                .chunks(page)
                .flat_map(|c| l.push(c.iter().map(|(i, p)| (i.as_str(), p.as_slice()))))
                .collect();
            assert_eq!(paged, whole, "page size {page}");
        }
    }

    #[test]
    fn freed_lanes_are_reused_and_orphan_roots_work() {
        let rows = lay(&[("x", &["a"]), ("y", &[]), ("z", &["a"]), ("a", &[])]);
        assert_eq!(rows[1].column, 1, "orphan root y gets a lane");
        assert_eq!(rows[2].column, 1, "y's freed lane is reused by z");
    }

    #[test]
    fn paging_continues_the_same_lanes() {
        let all: Vec<(String, Vec<String>)> = vec![
            ("m".into(), vec!["b".into(), "s".into()]),
            ("s".into(), vec!["a".into()]),
            ("b".into(), vec!["a".into()]),
            ("a".into(), vec![]),
        ];
        let one = {
            let mut l = Layout::new();
            l.push(all.iter().map(|(i, p)| (i.as_str(), p.as_slice())))
        };
        let mut l = Layout::new();
        let mut paged = l.push(all[..2].iter().map(|(i, p)| (i.as_str(), p.as_slice())));
        paged.extend(l.push(all[2..].iter().map(|(i, p)| (i.as_str(), p.as_slice()))));
        assert_eq!(one, paged);
    }

    fn lay_pinned(commits: &[(&str, &[&str])], tip: &str, page: usize) -> Vec<Row> {
        let owned: Vec<(String, Vec<String>)> = commits
            .iter()
            .map(|(id, ps)| (id.to_string(), ps.iter().map(|p| p.to_string()).collect()))
            .collect();
        let mut l = Layout::pinned(Some(tip.into()));
        owned
            .chunks(page)
            .flat_map(|c| l.push(c.iter().map(|(i, p)| (i.as_str(), p.as_slice()))))
            .collect()
    }

    /// A history where `f` (feature) is newer than main's commits and merges main in: without a
    /// pin, f takes lane 0 and main's line is pushed right.
    const FORKED: &[(&str, &[&str])] = &[
        ("f3", &["f2"]),
        ("m3", &["m2"]),
        ("f2", &["f1", "m2"]),
        ("m2", &["m1"]),
        ("f1", &["m1"]),
        ("m1", &["r"]),
        ("r", &[]),
    ];

    #[test]
    fn without_a_pin_the_newest_tip_takes_lane_0() {
        let rows = lay(FORKED);
        assert_eq!(rows[0].column, 0);
        assert_eq!(rows[1].column, 1, "m3 is pushed right");
        assert_eq!(
            Layout::pinned(None).push([("a", &[][..])]),
            lay(&[("a", &[])])
        );
    }

    #[test]
    fn the_pinned_first_parent_chain_keeps_lane_0_across_pages() {
        let chain = ["m3", "m2", "m1", "r"];
        for page in 1..=FORKED.len() {
            let rows = lay_pinned(FORKED, "m3", page);
            assert_eq!(rows, lay_pinned(FORKED, "m3", FORKED.len()), "page {page}");
            for (i, (id, _)) in FORKED.iter().enumerate() {
                if chain.contains(id) {
                    assert_eq!(rows[i].column, 0, "{id} on page size {page}");
                } else {
                    assert!(rows[i].column > 0, "{id} stays off lane 0");
                }
            }
        }
        // f3 is laid out before main's tip, in lane 1, and lane 0 is still empty there.
        let rows = lay_pinned(FORKED, "m3", 3);
        assert_eq!(rows[0].column, 1);
        assert_eq!(rows[0].top, vec![]);
    }

    #[test]
    fn a_merge_on_the_pinned_chain_sends_its_second_parent_right() {
        // m merges s into main; pinning main keeps b (main's first parent) in lane 0.
        let all: &[(&str, &[&str])] =
            &[("m", &["b", "s"]), ("s", &["a"]), ("b", &["a"]), ("a", &[])];
        let rows = lay_pinned(all, "m", 2);
        assert_eq!(
            rows.iter().map(|r| r.column).collect::<Vec<_>>(),
            [0, 1, 0, 0]
        );
        assert_eq!(rows, lay(all), "here the pin changes nothing");
    }

    #[test]
    fn lane_0_is_free_again_after_the_pinned_chain_ends() {
        let all: &[(&str, &[&str])] = &[("p", &[]), ("x", &["y"]), ("y", &[])];
        let rows = lay_pinned(all, "p", 1);
        assert_eq!(rows.iter().map(|r| r.column).collect::<Vec<_>>(), [0, 0, 0]);
    }

    #[test]
    fn a_pin_missing_from_the_graph_only_shifts_lines_right() {
        let rows = lay_pinned(&[("b", &["a"]), ("a", &[])], "gone", 1);
        assert!(rows.iter().all(|r| r.column == 1));
    }
}
