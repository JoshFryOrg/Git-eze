//! Back and forward through the commits a view selected, like a browser's history.

/// Visited items, oldest first, and where the view is in them.
#[derive(Clone, Debug, Default)]
pub struct History<T> {
    items: Vec<T>,
    at: usize,
}

const MAX: usize = 200;

impl<T: Clone + PartialEq> History<T> {
    /// Records a new visit: forward steps are dropped, a repeat of the current item is ignored.
    pub fn visit(&mut self, item: T) {
        if self.items.get(self.at) == Some(&item) {
            return;
        }
        if !self.items.is_empty() {
            self.items.truncate(self.at + 1);
        }
        self.items.push(item);
        if self.items.len() > MAX {
            self.items.remove(0);
        }
        self.at = self.items.len() - 1;
    }

    pub fn back(&mut self) -> Option<T> {
        if self.at == 0 || self.items.is_empty() {
            return None;
        }
        self.at -= 1;
        self.items.get(self.at).cloned()
    }

    pub fn forward(&mut self) -> Option<T> {
        if self.at + 1 >= self.items.len() {
            return None;
        }
        self.at += 1;
        self.items.get(self.at).cloned()
    }

    pub fn clear(&mut self) {
        self.items.clear();
        self.at = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_forward_and_a_new_visit_drops_forward() {
        let mut h = History::default();
        assert_eq!(h.back(), None);
        h.visit("a");
        h.visit("b");
        h.visit("b");
        h.visit("c");
        assert_eq!(h.back(), Some("b"));
        assert_eq!(h.back(), Some("a"));
        assert_eq!(h.back(), None);
        assert_eq!(h.forward(), Some("b"));
        h.visit("d");
        assert_eq!(h.forward(), None);
        assert_eq!(h.back(), Some("b"));
        assert_eq!(h.back(), Some("a"));
        h.clear();
        assert_eq!(h.back(), None);
    }
}
