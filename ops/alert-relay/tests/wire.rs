//! What reaches a collector, over a real socket.

mod support;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use prost::Message;
use support::*;
use xlqy_alert_relay::otlp::{request, Collector, Data, Request};
use xlqy_alert_relay::state::State;

/// Takes one request, answers with `status`, and gives back path and body.
fn answer_once(listener: TcpListener, status: &str) -> (String, Vec<u8>) {
    let (stream, _) = listener.accept().unwrap();
    let mut reader = BufReader::new(stream);
    let (mut path, mut length) = (String::new(), 0);
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).unwrap();
        if path.is_empty() {
            path = line.split(' ').nth(1).unwrap().to_owned();
        }
        if let Some(value) = line.to_ascii_lowercase().strip_prefix("content-length:") {
            length = value.trim().parse().unwrap();
        }
        if line == "\r\n" {
            break;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    write!(reader.get_mut(), "HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").unwrap();
    (path, body)
}

#[test]
fn a_withdrawn_number_is_sent_as_no_recorded_value() {
    // Arrange
    let mut state = State::default();
    feed(&mut state, &[probe(T0, 41), stats(T0 + 1, 41, 1500, 4)], T0 + 1);
    state.lost();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let collector = Collector::new(&format!("http://{}/", listener.local_addr().unwrap())).unwrap();
    let server = std::thread::spawn(move || answer_once(listener, "200 OK"));

    // Act
    let sent = collector.send(&request(&state.metrics(relay(T0 + 2)), relay(T0), relay(T0 + 2)));

    // Assert
    let (path, body) = server.join().unwrap();
    assert!(sent.is_ok());
    assert_eq!(path, "/v1/metrics");
    let received = Request::decode(&body[..]).unwrap();
    let metrics = &received.resource_metrics[0].scope_metrics[0].metrics;
    let data = |name: &str| metrics.iter().find(|metric| metric.name == name).unwrap().data.clone().unwrap();
    let Data::Gauge(frames) = data("xlqy_frames_per_minute") else { panic!("not a gauge") };
    assert_eq!((frames.data_points[0].as_double, frames.data_points[0].flags), (None, 1));
    let Data::Gauge(connected) = data("xlqy_host_connected") else { panic!("not a gauge") };
    assert_eq!((connected.data_points[0].as_double, connected.data_points[0].flags), (Some(0.0), 0));
    let Data::Sum(failures) = data("xlqy_save_failures_total") else { panic!("not a sum") };
    assert_eq!((failures.aggregation_temporality, failures.is_monotonic), (2, true));
}

/// The collector's exporter stops at the first point without a value.
#[test]
fn every_withdrawn_point_travels_alone() {
    // Arrange
    let mut state = State::default();
    feed(&mut state, &[probe(T0, 41)], T0);
    state.lost();

    // Act
    let request = request(&state.metrics(relay(T0)), relay(T0), relay(T0));

    // Assert
    let metrics = &request.resource_metrics[0].scope_metrics[0].metrics;
    let mut withdrawn_reasons = 0;
    for metric in metrics {
        let points = match metric.data.as_ref().unwrap() {
            Data::Gauge(gauge) => &gauge.data_points,
            Data::Sum(sum) => &sum.data_points,
        };
        assert!(points.len() == 1 || points.iter().all(|point| point.flags == 0), "{}", metric.name);
        withdrawn_reasons += usize::from(metric.name == "xlqy_log_lines_per_minute");
    }
    assert_eq!(withdrawn_reasons, 2 * xlqy_alert_relay::reason::Reason::ALL.len());
}

#[test]
fn a_collector_that_is_away_is_an_error_without_its_address() {
    // Arrange
    let address = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap();
    let collector = Collector::new(&format!("http://{address}")).unwrap();

    // Act
    let sent = collector.send(&request(&[], 0.0, 0.0));

    // Assert
    let error = format!("{:#}", sent.unwrap_err());
    assert_eq!(error, "the collector was not reached");
}
