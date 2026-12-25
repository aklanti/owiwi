//! Tracing and telemetry initialization.

use std::io;
use std::io::IsTerminal;
use std::mem;
use std::sync::Arc;
#[cfg(feature = "metrics")]
use std::time::Duration;

use bon::Builder;
#[cfg(feature = "clap")]
use clap_verbosity_flag::InfoLevel;
#[cfg(feature = "clap")]
use clap_verbosity_flag::Verbosity;
use opentelemetry::KeyValue;
use opentelemetry::global;
use opentelemetry::trace::TracerProvider as _;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::propagation::TraceContextPropagator;
use opentelemetry_sdk::trace::Sampler;
use tracing::Subscriber;
use tracing_error::ErrorLayer;
use tracing_subscriber::filter::Directive;
use tracing_subscriber::filter::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::format::Format;
use tracing_subscriber::layer::Layer;
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::reload;
use tracing_subscriber::util::SubscriberInitExt as _;

use super::FilterHandle;
use super::OwiwiGuard;
use super::env_vars;
use super::error::BoxError;
use super::error::Error;
use super::error::Result;
use super::trace::TraceExporter;
use crate::EventFormat;

/// Help heading for telemetry options.
pub const HELP_HEADING: &str = "Telemetry";

/// Configuration for initializing a [`tracing`] subscriber with OpenTelemetry.
///
/// When the `clap` feature is enabled, this type can be flattened into a CLI parser.
#[must_use]
#[non_exhaustive]
#[derive(Clone, Debug, Builder)]
#[cfg_attr(
    feature = "clap",
    derive(clap::Args),
    command(about = None, long_about = None)
)]
pub struct Owiwi {
    /// Service name.
    #[cfg_attr(
        feature = "clap",
        arg(long, help = "Service name for telemetry [env: OTEL_SERVICE_NAME]")
    )]
    #[builder(into)]
    pub service_name: Option<String>,
    /// Resource attributes, added to the ones in `OTEL_RESOURCE_ATTRIBUTES`.
    #[cfg_attr(
        feature = "clap",
        arg(
            long,
            help = "Resource attributes (key=value,key=value) [env: OTEL_RESOURCE_ATTRIBUTES]",
            value_parser = env_vars::parse_key_value,
            value_delimiter = ',',
        )
    )]
    #[builder(
        default,
        with = |attrs: impl IntoIterator<Item = (impl Into<String>, impl Into<String>)>| {
            attrs
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect()
        }
    )]
    pub resource_attrs: Vec<(String, String)>,

    /// Trace backend. Defaults to OTLP with spec values.
    #[cfg_attr(feature = "clap", arg(skip))]
    #[builder(default)]
    pub traces: TraceExporter,

    /// Span sampler. Defaults to the SDK default value
    /// when not set and `OTEL_TRACES_SAMPLER` is absent.
    #[cfg_attr(feature = "clap", arg(skip))]
    pub sampler: Option<Sampler>,

    /// Metric backend. Defaults to no metrics export.
    #[cfg(feature = "metrics")]
    #[cfg_attr(feature = "clap", arg(skip))]
    #[builder(default)]
    pub metrics: super::metrics::MetricExporter,

    /// The metrics export interval.
    #[cfg(feature = "metrics")]
    #[cfg_attr(
        feature = "clap",
        arg(
            long,
            help = "Metrics export interval (e.g. 30s, 1m) [env: OWIWI_METRICS_INTERVAL]",
        )
    )]
    pub metrics_interval: Option<jiff::SignedDuration>,

    /// Terminal filter directives, added to the ones in `RUST_LOG`.
    #[cfg_attr(
        feature = "clap",
        arg(long = "trace-directive", help = "Trace filter", value_delimiter = ',')
    )]
    #[builder(default, with = FromIterator::from_iter)]
    pub tracing_directives: Vec<Directive>,
    /// Filter directives for the OpenTelemetry export layer, used in place of `OWIWI_EXPORT_LOG`.
    ///
    /// Defaults to `info`. Spans of the `h2` crate are left out unless a directive names it.
    #[cfg_attr(
        feature = "clap",
        arg(
            long = "export-directive",
            help = "Export filter [env: OWIWI_EXPORT_LOG]",
            value_delimiter = ',',
        )
    )]
    #[builder(default, with = FromIterator::from_iter)]
    pub export_directives: Vec<Directive>,
    /// Event output format.
    #[cfg_attr(
        feature = "clap",
        arg(
            long,
            value_enum,
            help = "Output format for trace events",
            default_value_t = Default::default(),
        )
    )]
    #[builder(default)]
    pub event_format: EventFormat,
    /// The verbosity flags.
    #[cfg(feature = "clap")]
    #[command(flatten)]
    #[builder(default)]
    pub verbose: Verbosity<InfoLevel>,

    /// Disables all telemetry when `true`.
    #[cfg_attr(
        feature = "clap",
        arg(long, help = "Disable all telemetry [env: OTEL_SDK_DISABLED]")
    )]
    #[builder(default)]
    pub no_telemetry: bool,
}

impl Default for Owiwi {
    fn default() -> Self {
        Self::builder().build()
    }
}

impl Owiwi {
    /// Builds the configured trace and metric providers and installs the global subscriber.
    ///
    /// Returns an [`OwiwiGuard`] to keep until the program exits. Disabled telemetry changes only
    /// the export, not the terminal output.
    ///
    /// If a `log` logger was installed before, the call fails but the subscriber stays installed,
    /// without export.
    ///
    /// # Errors
    ///
    /// Returns an error when an exporter or filter is invalid, an OTLP exporter has no runtime, or
    /// a subscriber or `log` logger is already installed.
    ///
    /// # Examples
    ///
    /// ```no_run
    /// use owiwi::Owiwi;
    ///
    /// #[tokio::main]
    /// async fn main() -> owiwi::Result<()> {
    ///     let guard = Owiwi::builder()
    ///         .service_name("owiwi-test")
    ///         .build()
    ///         .try_init()?;
    ///
    ///     guard.shutdown_async().await
    /// }
    /// ```
    pub fn try_init(mut self) -> Result<OwiwiGuard> {
        let (filter_layer, reload_handle) = self
            .filter_layer()
            .map(reload::Layer::new)
            .map_err(Error::Filter)?;
        let guard = self.build_guard(FilterHandle {
            inner: Arc::new(move |filter| {
                reload_handle
                    .reload(filter)
                    .map_err(|err| Error::Filter(err.into()))
            }),
        })?;

        let otel_layer = match &guard.tracer_provider {
            Some(tracer_provider) => {
                let export_filter = self.export_filter_layer().map_err(Error::Filter)?;
                let layer = tracing_opentelemetry::layer()
                    .with_tracer(tracer_provider.tracer(env!("CARGO_PKG_NAME")))
                    .with_filter(export_filter);
                Some(layer)
            }
            None => None,
        };

        // A layer without a filter would enable every TRACE span and event.
        let error_layer = ErrorLayer::default().with_filter(LevelFilter::INFO);
        let fmt_layer = self.fmt_layer().with_filter(filter_layer);

        tracing_subscriber::registry()
            .with(otel_layer)
            .with(error_layer)
            .with(fmt_layer)
            .try_init()
            .map_err(|err| Error::AlreadyInitialized(err.into()))?;

        if let Some(tracer_provider) = &guard.tracer_provider {
            global::set_text_map_propagator(TraceContextPropagator::new());
            global::set_tracer_provider(tracer_provider.clone());
        }
        #[cfg(feature = "metrics")]
        if let Some(meter_provider) = &guard.meter_provider {
            global::set_meter_provider(meter_provider.clone());
        }

        Ok(guard)
    }

    /// Builds the configured providers, or none when telemetry is disabled.
    fn build_guard(&mut self, filter_handle: FilterHandle) -> Result<OwiwiGuard> {
        if self.is_disabled() {
            return Ok(OwiwiGuard {
                tracer_provider: None,
                #[cfg(feature = "metrics")]
                meter_provider: None,
                filter_handle,
            });
        }
        let resource = self.build_resource();

        #[cfg(feature = "metrics")]
        let meter_provider = {
            let interval = self.export_interval().map_err(Error::Exporter)?;
            mem::take(&mut self.metrics).build_provider(resource.clone(), interval)?
        };
        let tracer_provider =
            mem::take(&mut self.traces).build_provider(resource, self.sampler.take())?;

        Ok(OwiwiGuard {
            tracer_provider: Some(tracer_provider),
            #[cfg(feature = "metrics")]
            meter_provider,
            filter_handle,
        })
    }

    /// Builds an OpenTelemetry [`Resource`].
    fn build_resource(&mut self) -> Resource {
        let attrs = mem::take(&mut self.resource_attrs);
        let attrs = attrs
            .into_iter()
            .map(|(key, value)| KeyValue::new(key, value));
        let builder = Resource::builder().with_attributes(attrs);

        // The SDK lets `service.name` from the attributes replace the variable.
        let service_name = self
            .service_name
            .take()
            .filter(|name| !name.is_empty())
            .or_else(|| env_vars::read(env_vars::OTEL_SERVICE_NAME));
        match service_name {
            Some(name) => builder.with_service_name(name),
            None => builder,
        }
        .build()
    }

    /// Returns the metrics export interval, if one is set.
    #[cfg(feature = "metrics")]
    fn export_interval(&self) -> Result<Option<Duration>, BoxError> {
        let invalid = |err: jiff::Error| format!("invalid metrics interval: {err}");

        let mut interval = self.metrics_interval;
        if interval.is_none()
            && let Some(value) = env_vars::read(env_vars::OWIWI_METRICS_INTERVAL)
        {
            interval = Some(value.parse().map_err(invalid)?);
        }
        Ok(interval
            .map(Duration::try_from)
            .transpose()
            .map_err(invalid)?)
    }

    /// Creates a formatting layer that writes to stderr.
    fn fmt_layer<S>(&self) -> Box<dyn Layer<S> + Send + Sync>
    where
        S: Subscriber + for<'span> LookupSpan<'span>,
    {
        let color = io::stderr().is_terminal() && env_vars::read("NO_COLOR").is_none();
        let layer = tracing_subscriber::fmt::layer()
            .with_writer(io::stderr)
            .with_ansi(color);

        let format: Format = Format::default();
        match self.event_format {
            EventFormat::Compact => layer
                .event_format(format.compact().with_target(false).without_time())
                .boxed(),
            EventFormat::Full => layer.event_format(format).boxed(),
            EventFormat::Pretty => layer.event_format(format.pretty()).boxed(),
        }
    }

    /// Creates a filter layer from the configuration.
    ///
    /// A verbosity flag replaces `RUST_LOG`, and the directives are added to either.
    fn filter_layer(&self) -> Result<EnvFilter, BoxError> {
        #[cfg(feature = "clap")]
        let (level, flagged): (LevelFilter, bool) = (
            self.verbose.tracing_level_filter(),
            self.verbose.is_present(),
        );
        #[cfg(not(feature = "clap"))]
        let (level, flagged) = (LevelFilter::INFO, false);

        let mut builder = EnvFilter::builder();
        if flagged || self.tracing_directives.is_empty() {
            builder = builder.with_default_directive(level.into());
        }
        let filter = if flagged {
            builder.parse("")?
        } else {
            builder.from_env()?
        };

        Ok(self
            .tracing_directives
            .iter()
            .cloned()
            .fold(filter, EnvFilter::add_directive))
    }

    /// Creates the filter of the export layer from the configuration.
    fn export_filter_layer(&self) -> Result<EnvFilter, BoxError> {
        let directives = if self.export_directives.is_empty() {
            env_vars::read(env_vars::OWIWI_EXPORT_LOG).unwrap_or_else(|| "info".to_owned())
        } else {
            "error".to_owned()
        };
        // At TRACE, the h2 spans of one export would be sent by the next one.
        let filter = EnvFilter::try_new(format!("h2=off,{directives}"))?;

        Ok(self
            .export_directives
            .iter()
            .cloned()
            .fold(filter, EnvFilter::add_directive))
    }

    fn is_disabled(&self) -> bool {
        self.no_telemetry
            || env_vars::read(env_vars::OTEL_SDK_DISABLED)
                .is_some_and(|value| value.eq_ignore_ascii_case("true"))
    }
}

#[cfg(test)]
mod tests {
    use googletest::expect_that;
    use googletest::gtest;
    use googletest::matchers::contains_substring;
    use googletest::matchers::eq;
    use googletest::matchers::some;
    use opentelemetry::Key;

    use super::*;

    #[gtest]
    fn build_resource_sets_service_name() {
        let mut owiwi = Owiwi::builder().service_name("test_service").build();
        let resource = owiwi.build_resource();
        let key = Key::new("service.name");
        let name = resource.get(&key).map(|v| String::from(v.as_str()));
        expect_that!(name, some(eq("test_service")));
    }

    #[gtest]
    fn filter_layer_with_directives() {
        let owiwi = Owiwi::builder()
            .tracing_directives(vec![
                "info".parse().expect("valid directive"),
                "my_crate=debug".parse().expect("valid directive"),
            ])
            .build();

        let filter = owiwi.filter_layer().expect("a valid filter");
        expect_that!(filter.max_level_hint(), some(eq(LevelFilter::DEBUG)));
    }

    #[gtest]
    fn trace_export_directive_keeps_h2_off() {
        let owiwi = Owiwi::builder()
            .export_directives([LevelFilter::TRACE.into()])
            .build();

        let filter = owiwi.export_filter_layer().expect("a valid filter");
        expect_that!(filter.to_string(), contains_substring("h2=off"));
    }

    #[gtest]
    fn build_resource_with_custom_attributes() {
        let mut owiwi = Owiwi::builder()
            .resource_attrs([("env", "staging"), ("region", "us-east-1")])
            .build();

        let resource = owiwi.build_resource();
        let env_key = Key::new("env");
        let env_val = resource.get(&env_key).map(|v| String::from(v.as_str()));
        expect_that!(env_val, some(eq("staging")));
    }

    #[gtest]
    fn filter_layer_defaults_to_info() {
        let owiwi = Owiwi::default();
        let filter = owiwi.filter_layer().expect("a valid filter");
        expect_that!(filter.max_level_hint(), some(eq(LevelFilter::INFO)));
    }

    #[gtest]
    fn explicit_service_name_replaces_attribute() {
        let mut owiwi = Owiwi::builder()
            .service_name("api")
            .resource_attrs([("service.name", "web")])
            .build();

        let resource = owiwi.build_resource();
        let name = resource.get(&Key::new("service.name"));
        expect_that!(name.map(|value| value.to_string()), some(eq("api")));
    }
}

#[cfg(all(test, feature = "clap"))]
mod cli_tests {
    use clap::CommandFactory;
    use clap::Parser;
    use googletest::expect_that;
    use googletest::gtest;
    use googletest::matchers::elements_are;
    use googletest::matchers::eq;
    use googletest::matchers::none;
    use googletest::matchers::some;
    use rstest::rstest;

    use super::*;

    #[derive(Debug, Parser)]
    struct Cli {
        #[command(flatten)]
        owiwi: Owiwi,
        input: Option<String>,
    }

    #[gtest]
    fn resource_attrs_flag_splits_list() {
        let cli =
            Cli::try_parse_from(["app", "--resource-attrs", "a=1,b=2"]).expect("valid arguments");

        expect_that!(
            &cli.owiwi.resource_attrs,
            elements_are![(eq("a"), eq("1")), (eq("b"), eq("2"))]
        );
    }

    #[gtest]
    fn trace_directive_flag_takes_one_value() {
        let cli = Cli::try_parse_from(["app", "--trace-directive", "info", "input.txt"])
            .expect("valid arguments");

        expect_that!(cli.input.as_deref(), some(eq("input.txt")));
    }

    #[gtest]
    #[rstest]
    #[case("-v", LevelFilter::DEBUG)]
    #[case("-q", LevelFilter::WARN)]
    fn verbosity_flag_sets_terminal_level(#[case] flag: &str, #[case] expected: LevelFilter) {
        let cli = Cli::try_parse_from(["app", flag]).expect("valid arguments");

        let filter = cli.owiwi.filter_layer().expect("a valid filter");
        expect_that!(filter.max_level_hint(), some(eq(expected)));
    }

    #[gtest]
    fn flattened_options_set_no_description() {
        let command = Cli::command();
        expect_that!(command.get_about().map(ToString::to_string), none());
        expect_that!(command.get_long_about().map(ToString::to_string), none());
    }
}
