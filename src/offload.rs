//! Async helpers. The one way blocking I/O that has no async form is awaited: HTTPS through `ureq` (author
//! pictures, Bitbucket Cloud, updates without gh, a hosted AI service) and the few file and archive steps of an update. The tree has no
//! async TLS client (`rulebook/dependencies.md`: no new dependency without strong reason), so
//! that work runs on smol's blocking pool, whose threads are made as needed and are not GPUI's,
//! and the caller awaits it holding no thread.

/// Runs `f` on the blocking pool and awaits its answer.
pub async fn unblock<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    // GPUI's UI-test scheduler allows no wakeups from other threads: the crate's tests run it
    // in place, as the runner does.
    #[cfg(test)]
    return f();
    #[cfg(not(test))]
    smol::unblock(f).await
}

/// Awaits every future at once and returns their answers in order: N slow provider reads take
/// as long as the slowest, not their sum. (smol has a two-way `zip` only.)
pub async fn join_all<F: std::future::Future>(
    futures: impl IntoIterator<Item = F>,
) -> Vec<F::Output> {
    let mut futures: Vec<_> = futures.into_iter().map(Box::pin).collect();
    let mut done: Vec<Option<F::Output>> = futures.iter().map(|_| None).collect();
    std::future::poll_fn(move |cx| {
        let mut pending = false;
        for (f, slot) in futures.iter_mut().zip(done.iter_mut()) {
            if slot.is_none() {
                match f.as_mut().poll(cx) {
                    std::task::Poll::Ready(v) => *slot = Some(v),
                    std::task::Poll::Pending => pending = true,
                }
            }
        }
        if pending {
            std::task::Poll::Pending
        } else {
            std::task::Poll::Ready(done.iter_mut().filter_map(Option::take).collect())
        }
    })
    .await
}

#[cfg(test)]
mod tests {
    use crate::git::Wait as _;

    #[test]
    fn join_all_keeps_the_order() {
        let out = super::join_all((0..4).map(|i| async move { i * 2 })).wait();
        assert_eq!(out, vec![0, 2, 4, 6]);
    }
}
