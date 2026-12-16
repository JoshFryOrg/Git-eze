//! Browser-style middle-click autoscroll: middle-click drops an anchor; the further the pointer moves
//! above or below it, the faster the list scrolls. Middle-click again, any other click or Escape stops.

use gpui_kit::{Pixels, Point, px};

/// Pointer distance from the anchor that does nothing, so a resting hand doesn't drift.
const DEAD_ZONE: f32 = 10.;
/// Pixels scrolled per frame for each pixel of distance past the dead zone.
const GAIN: f32 = 0.2;
/// Fastest scroll, pixels per frame (~60 fps).
const MAX_STEP: f32 = 400.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoScroll {
    pub anchor: Point<Pixels>,
    pub pointer: Point<Pixels>,
}

impl AutoScroll {
    pub fn new(at: Point<Pixels>) -> Self {
        Self {
            anchor: at,
            pointer: at,
        }
    }

    /// Pixels to scroll this frame: positive moves the content toward its end (down).
    pub fn step(&self) -> f32 {
        let dy = f32::from(self.pointer.y - self.anchor.y);
        let past = dy.abs() - DEAD_ZONE;
        if past <= 0. {
            return 0.;
        }
        (past * GAIN).min(MAX_STEP).copysign(dy)
    }
}

/// New scroll offset after scrolling `step` pixels. GPUI offsets run from 0 (top) down to
/// `-max_offset` (bottom).
pub fn apply(offset_y: Pixels, step: f32, max_offset: Pixels) -> Pixels {
    (offset_y - px(step)).clamp(-max_offset, px(0.))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::point;

    fn at(y: f32) -> AutoScroll {
        AutoScroll {
            anchor: point(px(0.), px(100.)),
            pointer: point(px(0.), px(100. + y)),
        }
    }

    #[test]
    fn dead_zone_then_proportional_both_ways() {
        assert_eq!(at(0.).step(), 0.);
        assert_eq!(at(9.).step(), 0.);
        assert!(at(60.).step() > 0., "below the anchor scrolls down");
        assert!(at(-60.).step() < 0., "above the anchor scrolls up");
        assert!(at(200.).step() > at(60.).step(), "further is faster");
        assert_eq!(at(100_000.).step(), MAX_STEP);
    }

    #[test]
    fn offset_stays_in_range() {
        assert_eq!(
            apply(px(0.), -50., px(1000.)),
            px(0.),
            "cannot scroll above the top"
        );
        assert_eq!(
            apply(px(-990.), 50., px(1000.)),
            px(-1000.),
            "nor past the end"
        );
        assert_eq!(apply(px(-100.), 10., px(1000.)), px(-110.));
    }
}
