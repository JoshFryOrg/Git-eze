//! Provider and network work runs off GPUI's background pool.
//!
//! GPUI's background executor has about one thread per core, and the git reads behind every
//! view share it. A `gh`, `glab` or `tea` call, or a picture download, blocks its thread for as
//! long as the provider takes to answer, which is forever when it is offline: a handful of them
//! held every thread and git stopped. `network` runs that work on smol's blocking pool instead
//! (threads made as needed), so git never waits for a provider.

use gpui_kit::gpui::{App, AsyncApp, BackgroundExecutor, Task};

/// Runs blocking provider or network work where it cannot hold up git reads.
pub trait Network {
    fn network<R: Send + 'static>(&self, f: impl FnOnce() -> R + Send + 'static) -> Task<R>;
}

fn run<R: Send + 'static>(
    ex: &BackgroundExecutor,
    f: impl FnOnce() -> R + Send + 'static,
) -> Task<R> {
    // GPUI's UI-test scheduler allows no wakeups from other threads: tests run it in place.
    #[cfg(not(test))]
    return ex.spawn(smol::unblock(f));
    #[cfg(test)]
    ex.spawn(async move { f() })
}

impl Network for App {
    fn network<R: Send + 'static>(&self, f: impl FnOnce() -> R + Send + 'static) -> Task<R> {
        run(self.background_executor(), f)
    }
}

impl Network for AsyncApp {
    fn network<R: Send + 'static>(&self, f: impl FnOnce() -> R + Send + 'static) -> Task<R> {
        run(self.background_executor(), f)
    }
}
