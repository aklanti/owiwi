//! RAII guard for the tracing and telemetry providers.

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tokio::task;
use tracing_subscriber::filter::EnvFilter;

use crate::error::Error;
use crate::error::Result;

/// The time limit on stopping the trace exporter.
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

/// Guard returned by [`Owiwi::try_init`](crate::Owiwi::try_init).
///
/// Keep it until the program exits, in a variable such as `_guard`. Dropping it exports the
/// buffered telemetry and stops the providers, and blocks the thread meanwhile. A drop on a
/// current-thread runtime, or after the runtime has stopped, loses that telemetry. Call
/// [`shutdown_async`](Self::shutdown_async) to avoid both.
#[must_use = "dropping the guard stops telemetry export"]
#[derive(Debug)]
pub struct OwiwiGuard {
    pub(crate) tracer_provider: Option<SdkTracerProvider>,
    #[cfg(feature = "metrics")]
    pub(crate) meter_provider: Option<opentelemetry_sdk::metrics::SdkMeterProvider>,
    pub(crate) filter_handle: FilterHandle,
}

/// Handle for changing the tracing filter at runtime.
#[derive(Clone)]
pub struct FilterHandle {
    pub(crate) inner: Arc<dyn Fn(EnvFilter) -> Result<()> + Send + Sync>,
}

impl OwiwiGuard {
    /// Exports the buffered telemetry and shuts down all providers, blocking the thread.
    ///
    /// Call this from synchronous code, while the runtime is alive.
    ///
    /// # Errors
    ///
    /// Returns an error when the last export fails or takes too long.
    pub fn shutdown(mut self) -> Result<()> {
        self.close().map_err(|err| Error::Shutdown(err.into()))
    }

    /// Exports the buffered telemetry and shuts down all providers.
    ///
    /// # Errors
    ///
    /// Returns an error when the last export fails or takes too long.
    ///
    /// # Panics
    ///
    /// Panics outside a Tokio runtime.
    pub async fn shutdown_async(self) -> Result<()> {
        task::spawn_blocking(move || self.shutdown())
            .await
            .map_err(|err| Error::Shutdown(err.into()))?
    }

    /// Returns a handle that replaces the active terminal filter.
    #[must_use]
    pub fn filter_handle(&self) -> FilterHandle {
        self.filter_handle.clone()
    }

    /// Exports the buffered telemetry and stops the providers that are still running.
    fn close(&mut self) -> OTelSdkResult {
        let result = self.tracer_provider.take().map_or(Ok(()), |provider| {
            // The provider's shutdown hides a failed export, a flush reports it.
            let flushed = provider.force_flush();
            let timeout = if flushed.is_ok() {
                SHUTDOWN_TIMEOUT
            } else {
                Duration::ZERO
            };
            flushed.and(provider.shutdown_with_timeout(timeout))
        });
        #[cfg(feature = "metrics")]
        let result = result.and(
            self.meter_provider
                .take()
                .map_or(Ok(()), |provider| provider.shutdown()),
        );
        result
    }
}

impl Drop for OwiwiGuard {
    fn drop(&mut self) {
        if let Err(err) = self.close() {
            eprintln!("telemetry did not shut down cleanly: {err}");
        }
    }
}

impl FilterHandle {
    /// Replaces the active filter.
    ///
    /// # Errors
    ///
    /// Returns an error when the subscriber is gone.
    pub fn reload(&self, new_filter: EnvFilter) -> Result<()> {
        (self.inner)(new_filter)
    }
}

impl fmt::Debug for FilterHandle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("FilterHandle").finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests {
    use googletest::expect_that;
    use googletest::gtest;
    use googletest::matchers::anything;
    use googletest::matchers::err;
    use googletest::matchers::pat;
    use opentelemetry::trace::Tracer as _;
    use opentelemetry::trace::TracerProvider as _;
    use opentelemetry_sdk::error::OTelSdkError;
    use opentelemetry_sdk::trace::SpanData;
    use opentelemetry_sdk::trace::SpanExporter;

    use super::*;

    #[derive(Debug)]
    struct FailingExporter;

    impl SpanExporter for FailingExporter {
        async fn export(&self, _batch: Vec<SpanData>) -> OTelSdkResult {
            Err(OTelSdkError::InternalFailure("unreachable".to_owned()))
        }
    }

    #[gtest]
    fn shutdown_reports_failed_export() {
        let provider = SdkTracerProvider::builder()
            .with_batch_exporter(FailingExporter)
            .build();
        drop(provider.tracer("test").start("span"));
        let guard = OwiwiGuard {
            tracer_provider: Some(provider),
            #[cfg(feature = "metrics")]
            meter_provider: None,
            filter_handle: FilterHandle {
                inner: Arc::new(|_filter| Ok(())),
            },
        };

        expect_that!(guard.shutdown(), err(pat!(Error::Shutdown(anything()))));
    }
}
