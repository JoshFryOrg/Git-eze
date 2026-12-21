//! The one Markdown view: the kit's `TextView::markdown` with the app's picture policy (never
//! fetched, D1 of the pull request and issue views plan) and its link routing. Pull request and
//! issue bodies, comments and the file preview all draw Markdown through [`view`].

use crate::app::markdown::{self, Route};
use gpui_kit::component::text::TextView;
use gpui_kit::{App, ClickEvent, ElementId, ImageSource, SharedString, Window};
use std::sync::Arc;

/// What a click on a link does; the caller decides (open in the app, or the browser).
pub type OnRoute = Arc<dyn Fn(Route, &mut Window, &mut App) + Send + Sync>;

/// Markdown from a provider or a file, ready to draw. `on_route` gets every clicked link; with
/// `None`, web links open in the browser and app links do nothing.
pub fn view(id: impl Into<ElementId>, source: &str, on_route: Option<OnRoute>) -> TextView {
    let text: SharedString = markdown::prepare_with(source, on_route.is_some()).into();
    TextView::markdown(id, text)
        // Pictures are never fetched: the app's only network of its own is author pictures.
        .image_source(|_| ImageSource::from(|_: &mut Window, _: &mut App| None))
        .selectable(true)
        .on_link_click(
            move |url: &SharedString, _: &ClickEvent, window: &mut Window, cx: &mut App| {
                let route = markdown::route(url);
                match (&on_route, route) {
                    (Some(f), r) => f(r, window, cx),
                    (None, Route::Web(u)) if is_web(&u) => cx.open_url(&u),
                    (None, _) => {}
                }
            },
        )
}

/// Only `http(s)` addresses go to the browser: a body may hold any scheme.
pub fn is_web(url: &str) -> bool {
    url.starts_with("https://") || url.starts_with("http://")
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_web_addresses_open() {
        assert!(super::is_web("https://e.test"));
        assert!(!super::is_web("file:///etc/passwd"));
        assert!(!super::is_web("javascript:x"));
    }
}
