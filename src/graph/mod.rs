//! Lane layout for the commit graph: a pure function from commits in topological order (child before
//! parent) to rows of lines. It keeps its lane state between calls so pages continue seamlessly.
//!
//! Each row is drawn in two halves. `top` lines run from a lane at the row's top edge to a lane at its
//! middle; `bottom` lines run from the middle to the bottom edge. The commit's dot sits at
//! (`column`, middle).

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub column: usize,
    /// (lane at top edge, lane at middle).
    pub top: Vec<(usize, usize)>,
    /// (lane at middle, lane at bottom edge).
    pub bottom: Vec<(usize, usize)>,
    /// Lanes in use across this row, for sizing the graph column.
    pub width: usize,
}

#[derive(Default)]
pub struct Layout {
    /// Which commit each lane is waiting for; `None` is a free lane.
    lanes: Vec<Option<String>>,
}

impl Layout {
    pub fn new() -> Self {
        Self::default()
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

        let column = match waiting.first() {
            Some(&c) => c,
            None => self.free_lane(),
        };
        // Lanes passing straight through, and lanes converging on this commit.
        for (i, lane) in self.lanes.iter().enumerate() {
            match lane {
                Some(want) if want == id => top.push((i, column)),
                Some(_) => top.push((i, i)),
                None => {}
            }
        }
        for &i in &waiting {
            self.lanes[i] = None;
        }

        // Parents: the first continues this column; others join a lane already waiting for them or
        // take a new one.
        // Lanes that pass through this row from above keep going, unless moved below.
        let mut through: Vec<Option<usize>> = self
            .lanes
            .iter()
            .enumerate()
            .map(|(i, l)| l.as_ref().map(|_| i))
            .collect();
        let mut edges: Vec<usize> = Vec::new();
        for (n, parent) in parents.iter().enumerate() {
            let existing = self
                .lanes
                .iter()
                .position(|l| l.as_deref() == Some(parent.as_str()));
            let lane = match (n, existing) {
                // The first parent is already awaited further right: pull that lane in to this
                // column so the line that started first keeps the lower lane.
                (0, Some(l)) if l > column => {
                    self.lanes[l] = None;
                    self.set(column, parent);
                    through[l] = Some(column);
                    column
                }
                (_, Some(l)) => l,
                (0, None) => {
                    self.set(column, parent);
                    column
                }
                (_, None) => {
                    let l = self.free_lane();
                    self.set(l, parent);
                    l
                }
            };
            if !edges.contains(&lane) {
                edges.push(lane);
            }
        }
        let mut bottom: Vec<(usize, usize)> = edges.iter().map(|&l| (column, l)).collect();
        for (i, to) in through.iter().enumerate() {
            if let Some(to) = to
                && !bottom.contains(&(i, *to))
            {
                bottom.push((i, *to));
            }
        }

        while matches!(self.lanes.last(), Some(None)) {
            self.lanes.pop();
        }
        let width = top
            .iter()
            .chain(bottom.iter())
            .flat_map(|&(a, b)| [a, b])
            .chain([column])
            .max()
            .map_or(1, |m| m + 1);
        Row {
            column,
            top,
            bottom,
            width,
        }
    }

    fn free_lane(&mut self) -> usize {
        match self.lanes.iter().position(Option::is_none) {
            Some(i) => i,
            None => {
                self.lanes.push(None);
                self.lanes.len() - 1
            }
        }
    }

    fn set(&mut self, lane: usize, id: &str) {
        if lane >= self.lanes.len() {
            self.lanes.resize(lane + 1, None);
        }
        self.lanes[lane] = Some(id.to_string());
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
        // b's parent a is already awaited in lane 1: that lane is pulled into lane 0.
        assert_eq!(rows[2].column, 0);
        assert_eq!(rows[2].bottom, vec![(0, 0), (1, 0)]);
        assert_eq!(rows[3].column, 0);
        assert_eq!(rows[3].top, vec![(0, 0)]);
        assert_eq!(rows[3].width, 1);
    }

    #[test]
    fn two_branch_tips_get_separate_lanes() {
        let rows = lay(&[("x", &["a"]), ("y", &["a"]), ("a", &[])]);
        assert_eq!(rows[0].column, 0);
        assert_eq!(rows[1].column, 1);
        // y joins lane 0, which keeps running down past y.
        assert_eq!(rows[1].top, vec![(0, 0)]);
        assert_eq!(rows[1].bottom, vec![(1, 0), (0, 0)]);
        assert_eq!(rows[2].top, vec![(0, 0)]);
    }

    #[test]
    fn octopus_merge_fans_out() {
        let rows = lay(&[("o", &["a", "b", "c"]), ("a", &[]), ("b", &[]), ("c", &[])]);
        assert_eq!(rows[0].bottom, vec![(0, 0), (0, 1), (0, 2)]);
        assert_eq!(rows[0].width, 3);
        assert_eq!(rows[3].column, 2);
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
}
