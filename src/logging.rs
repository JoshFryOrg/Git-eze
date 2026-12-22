//! What the program's own log may hold.

use tracing::{Level, Metadata};

/// Whether an event may be logged at all, whatever `RUST_LOG` asks for: at `trace` the HTTP
/// library writes out every byte it sends, sign-in headers and keys among them.
pub fn allowed(event: &Metadata<'_>) -> bool {
    !(event.target().starts_with("ureq") && *event.level() == Level::TRACE)
}

#[cfg(test)]
mod tests {
    use tracing::{Level, enabled};
    use tracing_subscriber::EnvFilter;
    use tracing_subscriber::filter::filter_fn;
    use tracing_subscriber::layer::SubscriberExt as _;

    #[test]
    fn sent_bytes_are_never_logged_even_when_asked_for() {
        let asked = tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::new("trace,ureq_proto::util=trace"))
            .finish()
            .with(filter_fn(super::allowed));
        tracing::subscriber::with_default(asked, || {
            assert!(!enabled!(target: "ureq_proto::util", Level::TRACE));
            assert!(!enabled!(target: "ureq::run", Level::TRACE));
            assert!(enabled!(target: "ureq::run", Level::DEBUG));
            assert!(enabled!(target: "git_eze", Level::TRACE));
        });
    }
}
