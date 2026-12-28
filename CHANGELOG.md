# Changelog

## [Unreleased]

## [2.0.0] - 2026-12-28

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

Write logs to stderr instead of stdout, and honour `NO_COLOR`

Show logs from `info` up by default. `-v` and `-q` change the level from there and replace
`RUST_LOG`, and an empty `RUST_LOG` counts as unset

Read `OTEL_SDK_DISABLED`, `OWIWI_EXPORT_LOG` and `OWIWI_METRICS_INTERVAL` the same way from the
builder and from clap

Accept `--resource-attrs`, which stopped the program, and `OTEL_RESOURCE_ATTRIBUTES` with clap

Make `Owiwi::service_name` optional. A name set in code or in `OTEL_SERVICE_NAME` wins over
`service.name` in the resource attributes

Take one comma-separated value per `--trace-directive` and `--export-directive`

Leave the description and help headings of a program that flattens `Owiwi` alone. Set the heading
with `next_help_heading = owiwi::HELP_HEADING`

Return an error from `OwiwiGuard::shutdown` when the last spans could not be exported, and add
`OwiwiGuard::shutdown_async` for async code

Make `Error` an enum to match on, with the cause in its source

Return an owned `FilterHandle` from `OwiwiGuard::filter_handle`, also when telemetry is disabled

Install the global tracer provider and the W3C trace context propagator

Stop enabling every TRACE span and event through `ErrorLayer`, which now records spans from INFO up

Mark `Owiwi` and the exporter types `#[non_exhaustive]`. Build them with their builders

Remove `TraceExporter::build_provider`, `MetricExporter::build_provider` and the formatter methods
of `EventFormat` from the public API

Re-export `ClientTlsConfig`, `Directive`, `EnvFilter` and `Sampler`, and export
`ParseEventFormatError`

Read a `timeout` such as `"10s"` and lowercase `EventFormat` names from settings files, let
`OtlpConfig` leave out any field, and reject unknown fields

Leave the spans of the `h2` crate out of the export unless a directive names it

## [1.2.0] - 2026-04-22

### Changes

Replace humantime crate with jiff

## [1.1.0] - 2026-04-21

### Changes

Bump tokio version


## [1.0.0] - 2026-04-19

Initial release.

[2.0.0]: https://github.com/aklanti/owiwi/releases/tag/v2.0.0
[1.0.0]: https://github.com/aklanti/owiwi/releases/tag/v1.0.0
