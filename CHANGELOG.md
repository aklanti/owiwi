# Changelog

## [Unreleased]

### Changes

Pass the configured `timeout` to the OTLP span exporter, which ignored it before

Verify HTTPS endpoints against the system roots, which were never loaded

Replace `MetricExporter::Prometheus`, `PrometheusConfig` and the `prometheus` feature with
`MetricExporter::Otlp`, since Prometheus does not accept OTLP over gRPC

Make `OtlpConfig::endpoint` and `OtlpConfig::timeout` optional. The exporter reads them from the
standard variables when unset, including the ones for a single signal, and
`OTEL_EXPORTER_OTLP_TIMEOUT` is in milliseconds

Hold `OtlpConfig::headers` values in `SecretString`, which `Debug` does not print

Accept every sampler name of the OpenTelemetry specification in `OTEL_TRACES_SAMPLER`.
`traceidratio` no longer follows the parent span, use `parentbased_traceidratio` for that

Apply the sampler to the console exporter

Return an error instead of a panic when an OTLP exporter is built outside a Tokio runtime, and run
the console exporter without one

Remove `OtlpConfig::build_exporter` from the public API

## [1.2.0] - 2026-04-22

### Changes

Replace humantime crate with jiff

## [1.1.0] - 2026-04-21

### Changes

Bump tokio version


## [1.0.0] - 2026-04-19

Initial release.

[1.0.0]: https://github.com/aklanti/owiwi/releases/tag/v1.0.0
