//! Takes the game server's key numbers from the game host and sends them to
//! an OpenTelemetry collector, so that a monitoring stack can raise alerts.
//!
//! * [`source`]: the one long-lived, read-only command on the game host.
//! * [`line`] and [`reason`]: what one line of its output says.
//! * [`state`]: what is known right now, and what is not known any more.
//! * [`otlp`]: the metrics on the wire.
//!
//! Neither metrics nor this program's own log carry player names, addresses
//! or the text of a log line: a line only becomes numbers and one of a fixed
//! set of reasons.

pub mod line;
pub mod otlp;
pub mod reason;
pub mod source;
pub mod state;
