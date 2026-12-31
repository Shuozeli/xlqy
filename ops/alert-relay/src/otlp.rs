//! OTLP metrics as protobuf over HTTP. Only the messages this relay sends,
//! with the field numbers of `opentelemetry/proto/metrics/v1/metrics.proto`.
//!
//! The usual SDK is not used because its gauges repeat their last value; a
//! withdrawn number has to be sent as "no recorded value", which makes the
//! collector drop the series at once instead of after its own five minutes.

use std::time::Duration;

use anyhow::{bail, Result};
use prost::Message;

use crate::state::{Metric, Point};

const NO_RECORDED_VALUE: u32 = 1;
const CUMULATIVE: i32 = 2;

#[derive(Clone, PartialEq, Message)]
pub struct Request {
    #[prost(message, repeated, tag = "1")]
    pub resource_metrics: Vec<ResourceMetrics>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ResourceMetrics {
    #[prost(message, optional, tag = "1")]
    pub resource: Option<Resource>,
    #[prost(message, repeated, tag = "2")]
    pub scope_metrics: Vec<ScopeMetrics>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Resource {
    #[prost(message, repeated, tag = "1")]
    pub attributes: Vec<KeyValue>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ScopeMetrics {
    #[prost(message, repeated, tag = "2")]
    pub metrics: Vec<MetricMessage>,
}

#[derive(Clone, PartialEq, Message)]
pub struct MetricMessage {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(string, tag = "2")]
    pub description: String,
    #[prost(oneof = "Data", tags = "5, 7")]
    pub data: Option<Data>,
}

#[derive(Clone, PartialEq, prost::Oneof)]
pub enum Data {
    #[prost(message, tag = "5")]
    Gauge(Gauge),
    #[prost(message, tag = "7")]
    Sum(Sum),
}

#[derive(Clone, PartialEq, Message)]
pub struct Gauge {
    #[prost(message, repeated, tag = "1")]
    pub data_points: Vec<NumberDataPoint>,
}

#[derive(Clone, PartialEq, Message)]
pub struct Sum {
    #[prost(message, repeated, tag = "1")]
    pub data_points: Vec<NumberDataPoint>,
    #[prost(int32, tag = "2")]
    pub aggregation_temporality: i32,
    #[prost(bool, tag = "3")]
    pub is_monotonic: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct NumberDataPoint {
    #[prost(fixed64, tag = "2")]
    pub start_time_unix_nano: u64,
    #[prost(fixed64, tag = "3")]
    pub time_unix_nano: u64,
    #[prost(double, optional, tag = "4")]
    pub as_double: Option<f64>,
    #[prost(message, repeated, tag = "7")]
    pub attributes: Vec<KeyValue>,
    #[prost(uint32, tag = "8")]
    pub flags: u32,
}

#[derive(Clone, PartialEq, Message)]
pub struct KeyValue {
    #[prost(string, tag = "1")]
    pub key: String,
    #[prost(message, optional, tag = "2")]
    pub value: Option<AnyValue>,
}

#[derive(Clone, PartialEq, Message)]
pub struct AnyValue {
    #[prost(string, optional, tag = "1")]
    pub string_value: Option<String>,
}

fn attribute(key: &str, value: &str) -> KeyValue {
    KeyValue { key: key.into(), value: Some(AnyValue { string_value: Some(value.into()) }) }
}

/// The metrics at `now`, from a relay that started at `started` (both unix
/// seconds).
pub fn request(metrics: &[Metric], started: f64, now: f64) -> Request {
    let nanos = |secs: f64| (secs * 1e6) as u64 * 1_000;
    let data_point = |point: &Point| NumberDataPoint {
        start_time_unix_nano: nanos(started),
        time_unix_nano: nanos(now),
        as_double: point.value,
        attributes: point.labels.iter().map(|(key, value)| attribute(key, value)).collect(),
        flags: if point.value.is_none() { NO_RECORDED_VALUE } else { 0 },
    };
    let message = |metric: &Metric, data_points: Vec<NumberDataPoint>| {
        let data = if metric.counter {
            Data::Sum(Sum { data_points, aggregation_temporality: CUMULATIVE, is_monotonic: true })
        } else {
            Data::Gauge(Gauge { data_points })
        };
        MetricMessage { name: metric.name.into(), description: metric.help.into(), data: Some(data) }
    };
    // The collector's Prometheus exporter stops reading a metric at its first
    // point without a value, so each of those goes in a message of its own.
    let messages = metrics.iter().flat_map(|metric| {
        let (valid, withdrawn): (Vec<_>, Vec<_>) = metric.points.iter().partition(|point| point.value.is_some());
        let valid = (!valid.is_empty()).then_some(valid);
        let groups = valid.into_iter().chain(withdrawn.into_iter().map(|point| vec![point]));
        groups.map(move |points| message(metric, points.into_iter().map(data_point).collect()))
    });
    Request {
        resource_metrics: vec![ResourceMetrics {
            resource: Some(Resource { attributes: vec![attribute("service.name", "xlqy-alert-relay")] }),
            scope_metrics: vec![ScopeMetrics { metrics: messages.collect() }],
        }],
    }
}

/// The collector's OTLP/HTTP receiver.
pub struct Collector {
    url: String,
    agent: ureq::Agent,
}

impl Collector {
    /// `endpoint` is the base, as in `OTEL_EXPORTER_OTLP_ENDPOINT`.
    pub fn new(endpoint: &str) -> Result<Self> {
        if !endpoint.starts_with("http://") {
            bail!("the collector's endpoint must start with http://");
        }
        let config = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10)));
        Ok(Self {
            url: format!("{}/v1/metrics", endpoint.trim_end_matches('/')),
            agent: config.build().into(),
        })
    }

    /// The error names no address: it ends up in a log.
    pub fn send(&self, request: &Request) -> Result<()> {
        let sent = self
            .agent
            .post(&self.url)
            .header("content-type", "application/x-protobuf")
            .send(&request.encode_to_vec()[..]);
        match sent {
            Ok(_) => Ok(()),
            Err(ureq::Error::StatusCode(code)) => bail!("the collector answered with status {code}"),
            Err(ureq::Error::Timeout(_)) => bail!("the collector did not answer in time"),
            Err(ureq::Error::HostNotFound) => bail!("the collector's name was not found"),
            Err(_) => bail!("the collector was not reached"),
        }
    }
}
