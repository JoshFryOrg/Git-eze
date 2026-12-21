//! Pictures in pull request and issue descriptions and comments (D1): asked for when the text
//! is drawn, fetched through the repository's provider program in the background
//! (`Forge::picture`, which runs `gh api` or `glab api` through `Runner`), checked
//! (`forge::pictures::accept`) and kept in the disk cache. Until then, and on any failure, the
//! picture is its alt text as a link.

use super::*;
use crate::forge::pictures::{self, Picture};

impl Tab {
    /// The provider that fetches pictures: the repository's, or a test's stand-in.
    fn picture_forge(&self, cx: &App) -> Option<Arc<dyn Forge>> {
        #[cfg(test)]
        if let Some(f) = &self.test_forge {
            return Some(f.clone());
        }
        self.gh(cx)
    }

    /// Markdown for a body or comment, with the pictures fetched so far drawn in place; starts
    /// fetching the ones the provider's program owns and nobody asked for yet.
    pub(in crate::ui::tab) fn body_view(
        &self,
        id: impl Into<ElementId>,
        body: &str,
        router: &crate::ui::markdown::OnRoute,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.want_pictures(body, cx);
        crate::ui::markdown::view_with_pictures(id, body, Some(router.clone()), &self.pictures)
            .into_any_element()
    }

    fn want_pictures(&self, body: &str, cx: &mut Context<Self>) {
        if self.settings.no_body_pictures {
            return;
        }
        let urls = crate::app::markdown::picture_urls(body);
        if urls.is_empty() {
            return;
        }
        let (Some(forge), Some(dir)) = (self.picture_forge(cx), pictures::cache_dir()) else {
            return;
        };
        // The cache is keyed by provider and repository too: a GitLab upload's address is
        // relative to its project.
        let scope = self
            .repo
            .as_ref()
            .map(|st| {
                format!(
                    "{:?}|{}|{}|",
                    st.forge.kind,
                    st.forge.host.as_deref().unwrap_or(""),
                    st.forge.repo
                )
            })
            .unwrap_or_default();
        for url in urls {
            if !forge.owns_picture(&url) || !self.pictures.begin(&url) {
                continue;
            }
            let (store, forge, dir, key) = (
                self.pictures.clone(),
                forge.clone(),
                dir.clone(),
                format!("{scope}{url}"),
            );
            cx.spawn(async move |this, cx| {
                let found = {
                    let (dir, key) = (dir.clone(), key.clone());
                    // Looking in the cache folder is disk work.
                    cx.background_spawn(async move { pictures::cached(&dir, &key) })
                        .await
                };
                let result = match found {
                    Some(path) => Picture::Ready(path),
                    None => match forge.picture(&url).await {
                        Ok(bytes) => cx
                            .background_spawn(async move {
                                // Checking the bytes and writing the cache is disk work.
                                pictures::save(&dir, &key, &bytes, pictures::CACHE_CAP_BYTES)
                            })
                            .await
                            .map_or(Picture::Failed, Picture::Ready),
                        Err(e) => {
                            tracing::debug!("picture not fetched: {e}");
                            Picture::Failed
                        }
                    },
                };
                store.finish(&url, result);
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }
}
