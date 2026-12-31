use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use anyhow::{ensure, Result};
use clap::Parser;

use xlqy_alert_relay::otlp::{request, Collector};
use xlqy_alert_relay::source::{retry_after, Source};
use xlqy_alert_relay::state::State;

/// Reads the game server's numbers over one SSH connection and sends them to
/// an OpenTelemetry collector.
#[derive(Parser)]
struct Args {
    /// The command that reaches the game host; it gets one shell command as
    /// its last argument. Words are split at spaces.
    #[arg(long, env = "XLQY_RELAY_SSH")]
    ssh: String,
    /// The collector's OTLP/HTTP base address (plain http, private network).
    #[arg(long, env = "OTEL_EXPORTER_OTLP_ENDPOINT")]
    otlp_endpoint: String,
    /// The game server's systemd unit.
    #[arg(long, env = "XLQY_RELAY_UNIT", default_value = "xlqy-server")]
    unit: String,
    /// The disk to watch: a path on it.
    #[arg(long, env = "XLQY_RELAY_DISK_PATH", default_value = "/")]
    disk_path: String,
    /// The save file; only the time of its last write is looked at.
    #[arg(long, env = "XLQY_RELAY_SAVE_FILE", default_value = "/var/lib/xlqy/save.sqlite3")]
    save_file: String,
    /// Seconds between two looks at the host.
    #[arg(long, env = "XLQY_RELAY_PROBE_SECS", default_value_t = 30, value_parser = clap::value_parser!(u32).range(5..=60))]
    probe_secs: u32,
    /// Seconds between two sends.
    #[arg(long, env = "XLQY_RELAY_PUSH_SECS", default_value_t = 15, value_parser = clap::value_parser!(u32).range(1..=60))]
    push_secs: u32,
}

/// A connection that lasted this long was a good one.
const GOOD_CONNECTION: Duration = Duration::from_secs(60);

fn unix_now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |since| since.as_secs_f64())
}

fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_ansi(false)
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()))
        .init();
    let args = Args::parse();
    let source = Source {
        prefix: args.ssh.split_whitespace().map(str::to_owned).collect(),
        unit: args.unit,
        disk_path: args.disk_path,
        save_file: args.save_file,
        probe_secs: args.probe_secs,
    };
    ensure!(!source.prefix.is_empty(), "the command to the game host is empty");
    let collector = Collector::new(&args.otlp_endpoint)?;
    let state = Arc::new(Mutex::new(State::default()));

    let read_into = Arc::clone(&state);
    let reader = std::thread::spawn(move || read_forever(&source, &read_into));
    send_forever(&collector, &state, Duration::from_secs(args.push_secs.into()), || reader.is_finished())
}

fn read_forever(source: &Source, state: &Mutex<State>) {
    let mut failures = 0;
    loop {
        let started = Instant::now();
        let ended = source.follow(state, unix_now);
        failures = if started.elapsed() >= GOOD_CONNECTION { 1 } else { failures + 1 };
        let wait = retry_after(failures);
        if let Err(error) = ended {
            tracing::warn!(retry_in_secs = wait.as_secs(), "{error:#}");
        }
        std::thread::sleep(wait);
    }
}

/// Sends for good. A collector that is away does not end it, and neither does
/// a network that comes up after this program.
fn send_forever(
    collector: &Collector,
    state: &Mutex<State>,
    every: Duration,
    reader_ended: impl Fn() -> bool,
) -> Result<()> {
    let started = unix_now();
    let mut sending = None;
    let mut connected = None;
    loop {
        ensure!(!reader_ended(), "the reader has ended");
        let now = unix_now();
        let (metrics, is_connected) = {
            let state = state.lock().unwrap();
            (state.metrics(now), state.is_connected(now))
        };
        if connected.replace(is_connected) != Some(is_connected) {
            tracing::info!(connected = is_connected, "game host");
        }
        let sent = collector.send(&request(&metrics, started, now));
        if sending.replace(sent.is_ok()) != Some(sent.is_ok()) {
            match &sent {
                Ok(()) => tracing::info!("sending metrics"),
                Err(error) => tracing::warn!("not sending metrics: {error:#}"),
            }
        }
        std::thread::sleep(every);
    }
}
