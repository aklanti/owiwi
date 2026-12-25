//! Error type of the crate.

/// Convenience alias for a result with the crate's [`Error`].
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// The boxed cause of an [`Error`].
pub(crate) type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// An error setting up, changing or shutting down telemetry.
#[non_exhaustive]
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A global subscriber or a `log` logger is already installed.
    #[error("a global subscriber or logger is already installed")]
    AlreadyInitialized(#[source] BoxError),
    /// An exporter could not be built from its configuration.
    #[error("the exporter could not be set up")]
    Exporter(#[source] BoxError),
    /// A filter is invalid or could not be applied.
    #[error("the filter is invalid or could not be applied")]
    Filter(#[source] BoxError),
    /// An OTLP exporter was built outside a Tokio runtime.
    #[error("no Tokio runtime is running")]
    NoTokioRuntime,
    /// The last telemetry could not be exported.
    #[error("telemetry did not shut down cleanly")]
    Shutdown(#[source] BoxError),
}
