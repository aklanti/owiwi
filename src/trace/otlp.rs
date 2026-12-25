use std::time::Duration;

use bon::Builder;
use http::HeaderMap;
use http::HeaderName;
use http::HeaderValue;
use opentelemetry_otlp::OTEL_EXPORTER_OTLP_ENDPOINT;
use opentelemetry_otlp::OTEL_EXPORTER_OTLP_TRACES_ENDPOINT;
use opentelemetry_otlp::SpanExporter;
use opentelemetry_otlp::WithExportConfig;
use opentelemetry_otlp::WithTonicConfig;
use opentelemetry_otlp::tonic_types::metadata::MetadataMap;
use opentelemetry_otlp::tonic_types::transport::ClientTlsConfig;
use secrecy::ExposeSecret;
use secrecy::SecretString;
use tokio::runtime::Handle;
use url::Url;

use crate::env_vars;
use crate::error::BoxError;
use crate::error::Error;
use crate::error::Result;

/// Configuration for an OTLP exporter.
///
/// An endpoint or timeout that is not set comes from the variable of the exported signal, such as
/// `OTEL_EXPORTER_OTLP_TRACES_ENDPOINT`, then from the shared one, such as
/// `OTEL_EXPORTER_OTLP_ENDPOINT`.
#[must_use]
#[non_exhaustive]
#[derive(Clone, Debug, Default, Builder)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(default, deny_unknown_fields)
)]
pub struct OtlpConfig {
    /// Exporter endpoint.
    pub endpoint: Option<Url>,

    /// Export timeout.
    #[cfg_attr(
        feature = "serde",
        serde(deserialize_with = "jiff::fmt::serde::unsigned_duration::optional::deserialize")
    )]
    pub timeout: Option<Duration>,

    /// Additional gRPC metadata headers.
    ///
    /// The exporter also sends the headers of the environment variables, and those replace a
    /// header of the same name.
    #[builder(
        default,
        with = |headers: impl IntoIterator<Item = (impl Into<String>, impl Into<SecretString>)>| {
            headers
                .into_iter()
                .map(|(name, value)| (name.into(), value.into()))
                .collect()
        }
    )]
    pub headers: Vec<(String, SecretString)>,

    /// A TLS configuration to use instead of the system roots.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub tls_config: Option<ClientTlsConfig>,
}

impl OtlpConfig {
    /// Builds the OTLP span exporter from this configuration.
    pub(crate) fn build_exporter(self) -> Result<SpanExporter> {
        let builder = SpanExporter::builder().with_tonic();
        self.apply(builder, OTEL_EXPORTER_OTLP_TRACES_ENDPOINT)?
            .build()
            .map_err(|err| Error::Exporter(err.into()))
    }

    /// Applies this configuration to the builder of the signal whose endpoint variable is given.
    pub(crate) fn apply<B>(self, builder: B, endpoint_variable: &str) -> Result<B>
    where
        B: WithExportConfig + WithTonicConfig,
    {
        // The gRPC channel spawns a task, which panics outside a runtime.
        if Handle::try_current().is_err() {
            return Err(Error::NoTokioRuntime);
        }

        let metadata = self.metadata().map_err(Error::Exporter)?;
        let mut builder = builder.with_metadata(metadata);
        if self.uses_tls(endpoint_variable) {
            let tls = self
                .tls_config
                .unwrap_or_else(|| ClientTlsConfig::default().with_enabled_roots());
            builder = builder.with_tls_config(tls);
        }
        if let Some(endpoint) = self.endpoint {
            builder = builder.with_endpoint(endpoint);
        }
        if let Some(timeout) = self.timeout {
            builder = builder.with_timeout(timeout);
        }
        Ok(builder)
    }

    /// Returns `true` if the exporter connects to its endpoint over TLS.
    fn uses_tls(&self, endpoint_variable: &str) -> bool {
        if let Some(endpoint) = &self.endpoint {
            return endpoint.scheme() == "https";
        }

        // The exporter reads an address without a scheme as HTTPS.
        [endpoint_variable, OTEL_EXPORTER_OTLP_ENDPOINT]
            .into_iter()
            .find_map(env_vars::read)
            .is_some_and(|endpoint| !endpoint.starts_with("http://"))
    }

    /// Builds the gRPC metadata from the configured headers.
    fn metadata(&self) -> Result<MetadataMap, BoxError> {
        let mut headers = HeaderMap::with_capacity(self.headers.len());
        for (name, value) in &self.headers {
            let key = HeaderName::try_from(name.as_str())
                .map_err(|_err| format!("invalid metadata key `{name}`"))?;
            let mut value = HeaderValue::try_from(value.expose_secret())
                .map_err(|_err| format!("invalid metadata value for header `{name}`"))?;
            value.set_sensitive(true);
            headers.append(key, value);
        }
        Ok(MetadataMap::from_headers(headers))
    }
}

#[cfg(test)]
mod tests {
    use googletest::expect_that;
    use googletest::gtest;
    use googletest::matchers::anything;
    use googletest::matchers::contains_substring;
    use googletest::matchers::eq;
    use googletest::matchers::err;
    use googletest::matchers::not;
    use googletest::matchers::ok;
    use googletest::matchers::pat;
    use googletest::matchers::some;

    use super::*;

    #[tokio::test]
    #[gtest]
    async fn can_create_a_span_exporter() {
        let config = OtlpConfig::builder()
            .endpoint("http://test.example".parse().expect("to be valid"))
            .timeout(Duration::ZERO)
            .build();

        let result: Result<SpanExporter, _> = config.build_exporter();
        expect_that!(result, ok(anything()));
    }

    #[gtest]
    fn metadata_contains_headers() {
        let config = OtlpConfig::builder()
            .endpoint("http://test.example".parse().expect("to be valid"))
            .timeout(Duration::ZERO)
            .maybe_headers(Some(vec![("x-api-key".to_owned(), "test".to_owned())]))
            .build();
        let metadata = config.metadata().expect("valid metadata");
        expect_that!(metadata.get("x-api-key"), some(eq("test")));
    }

    #[gtest]
    fn metadata_rejects_invalid_header_value() {
        let config = OtlpConfig::builder()
            .endpoint("http://localhost:4317".parse().expect("to be valid"))
            .timeout(Duration::ZERO)
            .headers(vec![("valid-key".to_owned(), "\0baad-value".to_owned())])
            .build();
        let result = config.metadata();
        expect_that!(result, err(anything()));
    }

    #[gtest]
    fn metadata_keeps_repeated_headers() {
        let config = OtlpConfig::builder()
            .headers([("x-tenant", "blue"), ("x-tenant", "green")])
            .build();
        let metadata = config.metadata().expect("valid metadata");
        expect_that!(metadata.get_all("x-tenant").iter().count(), eq(2));
    }

    #[gtest]
    fn debug_hides_header_values() {
        let config = OtlpConfig::builder()
            .headers([("authorization", "Bearer hunter2")])
            .build();
        expect_that!(format!("{config:?}"), not(contains_substring("hunter2")));
    }

    #[cfg(feature = "serde")]
    #[gtest]
    fn deserialize_reads_partial_settings() {
        let config: OtlpConfig =
            serde_json::from_str(r#"{ "timeout": "10s" }"#).expect("valid settings");
        expect_that!(config.timeout, some(eq(Duration::from_secs(10))));
    }

    #[gtest]
    fn build_exporter_outside_runtime_fails() {
        expect_that!(
            OtlpConfig::default().build_exporter(),
            err(pat!(Error::NoTokioRuntime))
        );
    }
}
