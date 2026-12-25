//! OpenTelemetry trace setup.

#[cfg(feature = "honeycomb")]
mod honeycomb;
pub(crate) mod otlp;
#[cfg(feature = "honeycomb")]
#[doc(inline)]
pub use honeycomb::HoneycombConfig;
use opentelemetry_sdk::resource::Resource;
use opentelemetry_sdk::trace::Sampler;
use opentelemetry_sdk::trace::SdkTracerProvider;
pub use otlp::OtlpConfig;

use crate::error::Error;

/// The trace backend.
#[non_exhaustive]
#[derive(Clone, Debug)]
pub enum TraceExporter {
    /// Export span to stdout.
    #[cfg(feature = "console")]
    Console,

    /// Export to Honeycomb.
    #[cfg(feature = "honeycomb")]
    Honeycomb(HoneycombConfig),

    /// Export through OTLP/gRPC to a collector.
    Otlp(OtlpConfig),
}

impl TraceExporter {
    /// Builds the tracer provider from the exporter backend.
    pub(crate) fn build_provider(
        self,
        resource: Resource,
        sampler: Option<Sampler>,
    ) -> Result<SdkTracerProvider, Error> {
        let mut builder = SdkTracerProvider::builder().with_resource(resource);
        if let Some(sampler) = sampler {
            builder = builder.with_sampler(sampler);
        }

        let builder = match self {
            #[cfg(feature = "console")]
            Self::Console => {
                builder.with_simple_exporter(opentelemetry_stdout::SpanExporter::default())
            }
            #[cfg(feature = "honeycomb")]
            Self::Honeycomb(config) => {
                builder.with_batch_exporter(OtlpConfig::from(config).build_exporter()?)
            }
            Self::Otlp(config) => builder.with_batch_exporter(config.build_exporter()?),
        };
        Ok(builder.build())
    }
}

impl Default for TraceExporter {
    fn default() -> Self {
        Self::Otlp(OtlpConfig::default())
    }
}

#[cfg(all(test, feature = "console"))]
mod tests {
    use googletest::expect_that;
    use googletest::gtest;
    use googletest::matchers::is_false;
    use opentelemetry::trace::Span as _;
    use opentelemetry::trace::Tracer as _;
    use opentelemetry::trace::TracerProvider as _;

    use super::*;

    #[gtest]
    fn console_exporter_applies_sampler() {
        let provider = TraceExporter::Console
            .build_provider(Resource::builder_empty().build(), Some(Sampler::AlwaysOff))
            .expect("the console exporter needs no setup");

        let span = provider.tracer("test").start("span");

        expect_that!(span.span_context().is_sampled(), is_false());
    }
}
