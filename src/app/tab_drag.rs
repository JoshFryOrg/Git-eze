//! Where a dragged tab goes, from the pointer's place on the screen: into a window's tab bar at
//! a place among its tabs, or out into a window of its own. Pure geometry; `ui::shell::drag` feeds
//! it and acts on it. All windows are measured in the same screen units.

/// How far, in screen units, the pointer may slip above or below the tab bar the drag started in
/// before the tab leaves it: a shaky hand reorders, a clear pull takes the tab out.
pub const SLACK: f32 = 16.;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }

    fn taller(self, by: f32) -> Self {
        Rect {
            y: self.y - by,
            h: self.h + 2. * by,
            ..self
        }
    }
}

/// One of the app's windows: the whole of it, and its tab bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place<I> {
    pub id: I,
    pub whole: Rect,
    pub bar: Rect,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target<I> {
    /// Over this window's tab bar.
    Bar(I),
    /// Anywhere else: the tab gets a window of its own.
    Out,
}

/// What a tab dragged from the window `source` is over at (`x`, `y`). `places` runs front to
/// back, so a tab bar covered by another window is never the target.
pub fn target<I: Copy + PartialEq>(source: I, places: &[Place<I>], x: f32, y: f32) -> Target<I> {
    if let Some(p) = places.iter().find(|p| p.id == source)
        && p.bar.taller(SLACK).contains(x, y)
    {
        return Target::Bar(source);
    }
    match places.iter().find(|p| p.whole.contains(x, y)) {
        Some(p) if p.id != source && p.bar.contains(x, y) => Target::Bar(p.id),
        _ => Target::Out,
    }
}

/// The place among tabs whose centres are `mids` (left to right, the dragged tab left out) for a
/// tab held at `x`. Counting only the others keeps a wide neighbour from swapping back and forth.
pub fn slot(mids: &[f32], x: f32) -> usize {
    mids.iter().filter(|m| **m < x).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(id: u8, x: f32, y: f32) -> Place<u8> {
        let whole = Rect {
            x,
            y,
            w: 1000.,
            h: 700.,
        };
        Place {
            id,
            whole,
            bar: Rect { h: 40., ..whole },
        }
    }

    #[test]
    fn the_tab_bar_under_the_pointer_takes_the_tab() {
        let places = [place(1, 0., 0.), place(2, 500., 300.)];
        assert_eq!(target(1, &places, 100., 20.), Target::Bar(1));
        assert_eq!(target(1, &places, 100., 50.), Target::Bar(1), "a slip");
        assert_eq!(target(1, &places, 100., 200.), Target::Out, "pulled out");
        assert_eq!(target(1, &places, 1200., 320.), Target::Bar(2));
        assert_eq!(target(1, &places, 1200., 600.), Target::Out);
        assert_eq!(target(1, &places, 3000., 20.), Target::Out, "the desktop");
        // Window 1 is in front: window 2's bar is covered there.
        assert_eq!(target(1, &places, 700., 320.), Target::Out);
        let behind = [place(2, 500., 300.), place(1, 0., 0.)];
        assert_eq!(target(1, &behind, 700., 320.), Target::Bar(2));
    }

    #[test]
    fn a_wide_neighbour_does_not_swap_back() {
        // Dragging a 60-wide tab past a 220-wide one: its centre is 170, then 110 once swapped.
        assert_eq!(slot(&[170.], 160.), 0);
        assert_eq!(slot(&[170.], 175.), 1);
        assert_eq!(slot(&[110.], 175.), 1);
        assert_eq!(slot(&[], 5.), 0);
    }
}
