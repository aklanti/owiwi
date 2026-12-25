[![Build Status][badge-actions]][url-actions]
[![Crates.io][badge-crate]][url-crate]
[![Documentation][badge-docs]][url-docs]
[![MPL-2.0 license][badge-license]][url-license]

# owiwi

Opinionated [`tracing`][url-tracing] subscriber with OpenTelemetry export.

## Known Limitations

- gRPC only. OTEL_EXPORTER_OTLP_PROTOCOL ignored
- Backend selection is programmatic. OTEL_TRACES_EXPORTER and OTEL_METRICS_EXPORTER are not read.
- OTLP endpoint/timeout/headers are not exposed as CLI flags. They are set with the builder or read from the environment variables below.
- An endpoint or timeout set in code wins over the environment. A header set in code loses to one of the same name in the environment.
- OTEL_EXPORTER_OTLP_HEADERS applies to every exporter, Honeycomb included. Put a token for the metrics collector alone in OTEL_EXPORTER_OTLP_METRICS_HEADERS.

## Install

```toml
[dependencies]
owiwi = { version = "1.2.0", features = ["console"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
tracing = "0.1"
```

## Usage

Default: OTLP export to `http://localhost:4317`. OTLP exporters need a running Tokio runtime.

```rust,no_run
use owiwi::Owiwi;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let guard = Owiwi::builder()
        .service_name("my-service")
        .build()
        .try_init()?;

    tracing::info!("credential issues");

    guard.shutdown_async().await?;
    Ok(())
}
```

Keep the returned [`OwiwiGuard`][url-owiwi-guard] until shutdown. Dropping it stops export.
`shutdown_async` exports the last spans without blocking the runtime, and returns an error if they
could not be sent. Use `shutdown` in synchronous code.

## Custom OTLP endpoint

```rust,no_run
use std::time::Duration;
use owiwi::{Owiwi, TraceExporter, OtlpConfig};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let otlp = OtlpConfig::builder()
        .endpoint("http://collector.internal:4317".parse()?)
        .timeout(Duration::from_secs(30))
        .build();

    let guard = Owiwi::builder()
        .service_name("my-service")
        .traces(TraceExporter::Otlp(otlp))
        .build()
        .try_init()?;

    guard.shutdown_async().await?;
    Ok(())
}
```

## Console (stdout)

```rust,no_run
use owiwi::{Owiwi, TraceExporter};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let guard = Owiwi::builder()
        .service_name("my-service")
        .traces(TraceExporter::Console)
        .build()
        .try_init()?;

    guard.shutdown()?;
    Ok(())
}
```

## Honeycomb

```rust,no_run
use std::time::Duration;
use owiwi::{Owiwi, TraceExporter, HoneycombConfig};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let honeycomb = HoneycombConfig::builder()
        .endpoint("https://api.honeycomb.io".parse()?)
        .api_key("your-api-key".into())
        .timeout(Duration::from_secs(5))
        .build();

    let guard = Owiwi::builder()
        .service_name("my-service")
        .traces(TraceExporter::Honeycomb(honeycomb))
        .build()
        .try_init()?;

    guard.shutdown_async().await?;
    Ok(())
}
```

## Metrics

Set `metrics` as well as `traces`. Metrics go to an OpenTelemetry collector. Prometheus does not
accept OTLP over gRPC, so it needs a collector in between.

```rust,no_run
use owiwi::{Owiwi, MetricExporter, OtlpConfig};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let otlp = OtlpConfig::builder()
        .endpoint("http://collector.internal:4317".parse()?)
        .build();

    let guard = Owiwi::builder()
        .service_name("my-service")
        .metrics(MetricExporter::Otlp(otlp))
        .build()
        .try_init()?;

    guard.shutdown_async().await?;
    Ok(())
}
```

## CLI Integration

Logs go to stderr, in colour when it is a terminal and `NO_COLOR` is unset or empty.

Flatten `Owiwi` into your CLI struct for the non-backend options (service name,
resource attributes, filters, event format, verbosity, disable flag). Backend
selection remains programmatic.

```toml
[dependencies]
clap = { version = "4", features = ["derive"] }
owiwi = { version = "1.2.0", features = ["clap"] }
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
tracing = "0.1"
```

```rust,no_run
use clap::Parser;
use owiwi::Owiwi;

#[derive(Debug, Clone, Parser)]
struct Cli {
    #[command(flatten, next_help_heading = owiwi::HELP_HEADING)]
    owiwi: Owiwi,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();
    let guard = cli.owiwi.try_init()?;
    guard.shutdown_async().await?;
    Ok(())
}
```

## Backends

| Backend | Variant | Feature |
|---------|---------|---------|
| Any OTLP collector | TraceExporter::Otlp(OtlpConfig) | *(default)* |
| Console (stdout) | TraceExporter::Console | console |
| [Honeycomb](https://honeycomb.io) | TraceExporter::Honeycomb(HoneycombConfig) | honeycomb |
| OTLP metrics | MetricExporter::Otlp(OtlpConfig) | metrics |
| Console metrics | MetricExporter::Console | console + metrics |

## Environment Variables

Per the [OpenTelemetry spec][url-otel-env] where applicable. With `clap`, each flagged variable also has a CLI flag, which wins over it. An empty variable counts as unset.

| Variable | Flag | |
|----------|------|-|
| OTEL_SERVICE_NAME | --service-name | Service name |
| OTEL_SDK_DISABLED | --no-telemetry | Disable telemetry when `true`, in any case |
| OTEL_RESOURCE_ATTRIBUTES | --resource-attrs | key=value,key=value. The flag adds to the variable |
| OTEL_EXPORTER_OTLP_ENDPOINT |  | OTLP endpoint |
| OTEL_EXPORTER_OTLP_TIMEOUT |  | OTLP timeout in milliseconds |
| OTEL_EXPORTER_OTLP_HEADERS |  | OTLP headers |
| OTEL_EXPORTER_OTLP_TRACES_* |  | The three above, for traces only |
| OTEL_EXPORTER_OTLP_METRICS_* |  | The three above, for metrics only |
| OTEL_TRACES_SAMPLER |  | always_on, always_off, traceidratio, or one of these prefixed with parentbased_ |
| OTEL_TRACES_SAMPLER_ARG |  | Sampler argument (e.g. ratio for traceidratio) |
| RUST_LOG | --trace-directive | Terminal filter (default: info). `-v` and `-q` replace it |
| OWIWI_EXPORT_LOG | --export-directive | Export filter (default: info). Name `h2` in it to export the spans of that crate |
| OWIWI_METRICS_INTERVAL | --metrics-interval | Metrics export interval (e.g. 30s) |

## Features

| Feature | | Default |
|---------|--|---------|
| clap | CLI flags via [clap::Args][url-clap-args] | yes |
| serde | [Deserialize][url-serde-deserialize] on `OtlpConfig`, `HoneycombConfig` and `EventFormat` | yes |
| console | Stdout exporters | no |
| honeycomb | [Honeycomb](https://honeycomb.io) exporter | no |
| metrics | Metrics via SdkMeterProvider | no |

## MSRV

1.100

## Acknowledgments

Inspired by [Instrumenting Axum][url-instrumenting-axum-blog].

## License

[MPL-2.0][url-license]

[badge-actions]: https://github.com/aklanti/owiwi/workflows/CI/badge.svg
[url-actions]: https://github.com/aklanti/owiwi/actions/workflows/main.yaml
[badge-crate]: https://img.shields.io/crates/v/owiwi
[url-crate]: https://crates.io/crates/owiwi
[badge-docs]: https://img.shields.io/docsrs/owiwi/latest
[url-docs]: https://docs.rs/owiwi/latest/owiwi
[badge-license]: https://img.shields.io/badge/License-MPL_2.0-blue.svg
[url-license]: LICENSE
[url-clap-args]: https://docs.rs/clap/4/clap/trait.Args.html
[url-serde-deserialize]: https://docs.rs/serde/1/serde/trait.Deserialize.html
[url-tracing]: https://docs.rs/tracing/0.1
[url-owiwi-guard]: https://docs.rs/owiwi/latest/owiwi/struct.OwiwiGuard.html
[url-otel-env]: https://opentelemetry.io/docs/specs/otel/configuration/sdk-environment-variables/
[url-instrumenting-axum-blog]: https://determinate.systems/blog/instrumenting-axum/
