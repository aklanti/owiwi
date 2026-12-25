//! Honeycomb configuration.

use std::time::Duration;

use bon::Builder;
use secrecy::SecretString;
use url::Url;

use crate::OtlpConfig;

/// Configuration for [Honeycomb](https://honeycomb.io) trace export.
#[non_exhaustive]
#[derive(Debug, Clone, Builder)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct HoneycombConfig {
    /// Exporter endpoint.
    pub endpoint: Url,
    /// API key.
    pub api_key: SecretString,
    /// Export timeout.
    #[cfg_attr(
        feature = "serde",
        serde(deserialize_with = "jiff::fmt::serde::unsigned_duration::required::deserialize")
    )]
    pub timeout: Duration,
}

impl From<HoneycombConfig> for OtlpConfig {
    fn from(config: HoneycombConfig) -> Self {
        OtlpConfig::builder()
            .endpoint(config.endpoint)
            .timeout(config.timeout)
            .headers([("x-honeycomb-team", config.api_key)])
            .build()
    }
}
