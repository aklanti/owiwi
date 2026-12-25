//! Metrics export.

use std::time::Duration;

use opentelemetry_otlp::OTEL_EXPORTER_OTLP_METRICS_ENDPOINT;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::metrics::PeriodicReader;
use opentelemetry_sdk::metrics::SdkMeterProvider;
use opentelemetry_sdk::metrics::exporter::PushMetricExporter;

use crate::Error;
use crate::OtlpConfig;

/// The metric backend.
#[expect(
    clippy::large_enum_variant,
    reason = "short-lived init value, not stored"
)]
#[non_exhaustive]
#[derive(Clone, Debug, Default)]
pub enum MetricExporter {
    /// Export metrics to stdout on a periodical interval.
    #[cfg(feature = "console")]
    Console,
    /// No metrics export.
    #[default]
    None,
    /// Export through OTLP/gRPC to a collector.
    Otlp(OtlpConfig),
}

impl MetricExporter {
    /// Builds the meter provider for this backend.
    ///
    /// It returns `None` when no backend is configured.
    pub(crate) fn build_provider(
        self,
        resource: Resource,
        interval: Option<Duration>,
    ) -> Result<Option<SdkMeterProvider>, Error> {
        match self {
            #[cfg(feature = "console")]
            Self::Console => {
                let exporter = opentelemetry_stdout::MetricExporter::default();
                Ok(Some(meter_provider(exporter, resource, interval)))
            }
            Self::None => Ok(None),
            Self::Otlp(config) => {
                let builder = opentelemetry_otlp::MetricExporter::builder().with_tonic();
                let exporter = config
                    .apply(builder, OTEL_EXPORTER_OTLP_METRICS_ENDPOINT)?
                    .build()
                    .map_err(|err| Error::Exporter(err.into()))?;
                Ok(Some(meter_provider(exporter, resource, interval)))
            }
        }
    }
}

/// Builds a meter provider that exports at the given interval.
fn meter_provider(
    exporter: impl PushMetricExporter,
    resource: Resource,
    interval: Option<Duration>,
) -> SdkMeterProvider {
    let mut builder = PeriodicReader::builder(exporter);
    if let Some(interval) = interval {
        builder = builder.with_interval(interval);
    }
    SdkMeterProvider::builder()
        .with_resource(resource)
        .with_reader(builder.build())
        .build()
}
