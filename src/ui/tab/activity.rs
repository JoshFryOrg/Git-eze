//! Showing that an action is running (maintainer, 2026-12-22: "it's not clear I'm switching until
//! the process finishes"). One pattern for every action, so it reads the same everywhere:
//!
//! - the header bar says it, always in the same place: "Switching to topic", how far along it is
//!   when git tells, then "Switched to topic", over a thin moving line;
//! - a spinner on what was acted on: the button, or the branch in place of its tick;
//! - the sections about to change are dimmed, and the buttons that would clash are off.
//!
//! It lasts until the screen shows the result (the refresh after the write), not until git exits.
//! Something over in a blink shows nothing, so staging a file does not flash.

use gpui_kit::component::Sizable as _;
use gpui_kit::component::progress::Progress as Bar;

use super::*;
use crate::ui::strings::{Dims, Doing};
use crate::ui::zoom::px;

/// Before this nothing shows: quicker reads as at once.
const SHOWN_MS: u64 = 150;
/// From this on it was a wait, so the end is announced.
const SLOW_MS: u64 = 500;

/// How solid a section stays while an action is about to change it: still readable.
const DIMMED: f32 = 0.5;

/// How far along git says it is, from its last progress line
/// (`Receiving objects:  45% (9/20)` is 45).
fn percent(line: &str) -> Option<f32> {
    let (before, _) = line.split_once('%')?;
    let digits = before
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |i| i + 1);
    before[digits..].parse().ok().filter(|p| *p <= 100.)
}

pub(super) struct Activity {
    id: u64,
    doing: Doing,
    about: SharedString,
    shown: bool,
    slow: bool,
    /// Git has finished; the refresh that shows the result has not.
    written: bool,
}

impl Activity {
    fn words(&self, verb: &'static str) -> SharedString {
        if self.about.is_empty() {
            verb.into()
        } else {
            format!("{verb} {}", self.about).into()
        }
    }
}

impl Tab {
    /// Says what the next write is, just before it is started; `about` is what it acts on
    /// (a branch), or empty.
    pub(super) fn doing(&mut self, doing: Doing, about: &str) {
        self.next_doing = Some((doing, about.to_string().into()));
    }

    /// Starts showing what [`Self::doing`] named (or `long`, a long command's own words), and
    /// answers which activity it is, for [`Self::activity_over`].
    pub(super) fn activity_begin(&mut self, long: Option<Doing>, cx: &mut Context<Self>) -> u64 {
        let next = self.next_doing.take();
        let (doing, about) = match long {
            Some(d) => (d, next.map(|n| n.1).unwrap_or_default()),
            None => next.unwrap_or((s::DOING, SharedString::default())),
        };
        self.activity_ids += 1;
        let id = self.activity_ids;
        self.activity_done = None;
        self.activity = Some(Activity {
            id,
            doing,
            about,
            shown: false,
            slow: false,
            written: false,
        });
        cx.spawn(async move |this, cx| {
            for (wait, slow) in [(SHOWN_MS, false), (SLOW_MS - SHOWN_MS, true)] {
                cx.background_executor()
                    .timer(Duration::from_millis(wait))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(a) = this.activity.as_mut().filter(|a| a.id == id) {
                        a.shown = true;
                        a.slow = slow;
                        cx.notify();
                    }
                });
            }
        })
        .detach();
        id
    }

    /// Work outside this repository has finished, so no refresh here will show it. Nothing
    /// happens when another activity has taken its place.
    pub(super) fn activity_over(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.activity.as_ref().is_some_and(|a| a.id == id) {
            self.activity_written();
            self.activity_on_screen(cx);
            cx.notify();
        }
    }

    /// Git has finished: shown until the refresh that follows.
    pub(super) fn activity_written(&mut self) {
        if let Some(a) = self.activity.as_mut() {
            a.written = true;
        }
    }

    /// The folder a worktree switch asked for has opened, and the refresh that follows ends the
    /// activity; or it has not, which ends it now. Anything else that runs is left alone.
    pub(super) fn switch_opened(&mut self, opened: bool) {
        if self.switching_to().is_none() {
            return;
        }
        if opened {
            self.activity_written();
        } else {
            self.activity_dropped();
        }
    }

    /// It failed, or turned into a question: the error or the dialog says the rest.
    pub(super) fn activity_dropped(&mut self) {
        self.activity = None;
    }

    /// The refresh has drawn the result: says so when it was a wait.
    pub(super) fn activity_on_screen(&mut self, cx: &mut Context<Self>) {
        let Some(a) = self.activity.take_if(|a| a.written) else {
            return;
        };
        if !a.slow {
            return;
        }
        self.activity_done = Some(a.words(a.doing.done.get()));
        let id = a.id;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(super::branches::DONE_SHOWN_MS))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.activity_ids == id {
                    this.activity_done = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// As if the wait had passed: a test's git may be quicker than it.
    #[cfg(test)]
    pub(super) fn activity_shown_now(&mut self) {
        if let Some(a) = self.activity.as_mut() {
            a.shown = true;
        }
    }

    fn shown_activity(&self) -> Option<&Activity> {
        self.activity.as_ref().filter(|a| a.shown)
    }

    /// Whether the button `id` started what is running.
    pub(super) fn spins(&self, id: &str) -> bool {
        self.shown_activity().is_some_and(|a| a.doing.button == id)
    }

    /// The branch being switched to. From the first moment: its label has already moved, and a
    /// tick there would say it is done.
    pub(super) fn switching_to(&self) -> Option<SharedString> {
        let a = self.activity.as_ref()?;
        (a.doing == s::SWITCHING).then(|| a.about.clone())
    }

    pub(super) fn is_switching(&self, label: &crate::app::ref_labels::Label) -> bool {
        // Not only the head: a branch open in another worktree becomes the head at the end.
        label.r#ref.kind == RefKind::Branch
            && self.switching_to().is_some_and(|to| to == label.text)
    }

    /// Whether anything is running long enough to show (the window's tab spins too).
    pub(crate) fn is_working(&self) -> bool {
        self.shown_activity().is_some()
    }

    /// How solid to draw the sections `part` covers: dimmed while they are about to change.
    pub(super) fn solidity(&self, part: Dims) -> f32 {
        let dims = self
            .shown_activity()
            .map_or(Dims::Nothing, |a| a.doing.dims);
        let changing = dims == Dims::All || (dims == Dims::Changes && part == Dims::Changes);
        if changing { DIMMED } else { 1. }
    }

    fn percent_done(&self) -> Option<f32> {
        percent(&self.progress.as_ref()?.line())
    }

    /// The line along the header bar's lower edge: moving, or filling when git says how far
    /// along it is. It takes no room, so nothing moves.
    pub(super) fn activity_line(&self) -> Option<Div> {
        let a = self.shown_activity()?;
        let done = self.percent_done();
        Some(
            div().absolute().bottom_0().left_0().right_0().child(
                Bar::new("activity-line")
                    .loading(done.is_none())
                    .value(done.unwrap_or_default())
                    .accessibility_label(a.words(a.doing.now.get()))
                    .with_size(px(2.)),
            ),
        )
    }

    /// The header bar's words: what is running, how far along, and Cancel where it can be; then
    /// what it finished.
    pub(super) fn activity_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let row = div()
            .id("activity")
            .flex()
            .items_center()
            .gap_2()
            .min_w_0()
            .text_sm();
        let words = |t: SharedString| crate::ui::labels::clip("activity-words", t).flex_shrink(1.);
        let Some(a) = &self.activity else {
            let done = words(self.activity_done.clone()?);
            let tick = crate::ui::icons::inline(crate::ui::icons::DONE).text_color(theme.success);
            return Some(row.child(tick).child(done).into_any_element());
        };
        if !a.shown {
            return None;
        }
        let row = row
            .child(crate::ui::pattern::spinner(cx))
            .child(words(a.words(a.doing.now.get())));
        let Some(p) = self.progress.clone() else {
            return Some(row.into_any_element());
        };
        // A percentage says it all; a hook's or a server's own words are shown as they come.
        let far = self
            .percent_done()
            .map_or_else(|| p.line(), |n| format!("{n:.0}%"));
        Some(
            row.child(
                crate::ui::labels::clip("activity-progress", far)
                    .max_w(px(crate::ui::layout::TOAST_LINE_W))
                    .text_color(theme.muted_foreground),
            )
            .child(crate::ui::toolbar::pointer(
                crate::ui::button::secondary("cancel-op", crate::ui::button::Size::Small)
                    .label(s::CANCEL)
                    .on_click(move |_, _, _| p.cancel()),
                true,
            ))
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::percent;

    #[test]
    fn reads_how_far_along_git_is() {
        assert_eq!(percent("Receiving objects:  45% (9/20)"), Some(45.));
        assert_eq!(percent("Updating files: 100% (3/3), done."), Some(100.));
        assert_eq!(percent("5%"), Some(5.));
        assert_eq!(percent("running the checks"), None);
        assert_eq!(percent("coverage is %d"), None);
    }
}
