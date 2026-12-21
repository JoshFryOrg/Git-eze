//! The one Markdown view: the kit's `TextView::markdown` with the app's picture policy and its
//! link routing. Pull request and issue bodies and comments draw through [`view_with_pictures`]
//! (pictures fetched by the provider's own program, D1); the file preview through [`view`]
//! (pictures never fetched).

use crate::app::markdown::{self, Route};
use crate::forge::pictures::Store;
use gpui_kit::component::text::TextView;
use gpui_kit::{App, ClickEvent, ElementId, ImageSource, SharedString, Window};
use std::sync::Arc;

/// What a click on a link does; the caller decides (open in the app, or the browser).
pub type OnRoute = Arc<dyn Fn(Route, &mut Window, &mut App) + Send + Sync>;

/// Markdown from a provider or a file, ready to draw. `on_route` gets every clicked link; with
/// `None`, web links open in the browser and app links do nothing.
pub fn view(id: impl Into<ElementId>, source: &str, on_route: Option<OnRoute>) -> TextView {
    let text: SharedString = markdown::prepare_with(source, on_route.is_some()).into();
    // Pictures are never fetched here: each is a link.
    finish(TextView::markdown(id, text), on_route)
        .image_source(|_| ImageSource::from(|_: &mut Window, _: &mut App| None))
}

/// As [`view`], with the pictures `store` already holds drawn in place (each linked to its
/// address); the rest stay links until fetched (`Tab::want_pictures`).
pub fn view_with_pictures(
    id: impl Into<ElementId>,
    source: &str,
    on_route: Option<OnRoute>,
    store: &Store,
) -> TextView {
    let text: SharedString =
        markdown::prepare_pictures(source, on_route.is_some(), &|u| store.ready(u).is_some())
            .into();
    let store = store.clone();
    finish(TextView::markdown(id, text), on_route).image_source(move |uri| {
        match store.ready(uri.as_ref()) {
            Some(path) => ImageSource::from(path),
            None => ImageSource::from(|_: &mut Window, _: &mut App| None),
        }
    })
}

fn finish(view: TextView, on_route: Option<OnRoute>) -> TextView {
    view.selectable(true).on_link_click(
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
