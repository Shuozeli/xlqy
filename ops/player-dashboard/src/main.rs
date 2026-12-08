//! `xlqy-player-dashboard`: read-only player activity dashboard.
//!
//! * `serve` collects every `--interval-secs` and serves the page and
//!   `/api/report` on `--bind` (a private network address).
//! * `ingest` fetches journal lines once (`--since`/`--until` for a backfill
//!   of a previous host; a bounded backfill keeps the live cursor).
//! * `snapshot` copies the character list from the live save once.
//! * `report` writes the current report to a file.
//!
//! `--ssh` is the SSH command prefix for the game host, e.g. `ssh game-host`.
//! Give journal times in UTC with the `UTC` suffix: `journalctl` otherwise
//! reads them in the host's time zone.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use xlqy_player_dashboard::collect::{self, Ssh};
use xlqy_player_dashboard::store::Store;
use xlqy_player_dashboard::web::{self, now_ms, App, Collector};

#[derive(Parser)]
#[command(version, about = "Read-only player activity dashboard for the game server")]
struct Cli {
    /// Local history (SQLite).
    #[arg(long, global = true, default_value = "history.sqlite3")]
    db: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Args, Clone)]
struct Remote {
    /// SSH command prefix for the game host.
    #[arg(long)]
    ssh: String,
    /// Seconds before a remote command is stopped.
    #[arg(long, default_value_t = 120)]
    remote_timeout_secs: u64,
}

impl Remote {
    fn ssh(&self) -> Ssh {
        Ssh {
            prefix: self.ssh.split_whitespace().map(str::to_string).collect(),
            timeout: Duration::from_secs(self.remote_timeout_secs),
        }
    }
}

#[derive(Subcommand)]
enum Command {
    Serve {
        #[command(flatten)]
        remote: Remote,
        /// Address to listen on, e.g. the host's Tailscale IP and a port.
        #[arg(long)]
        bind: SocketAddr,
        /// The built page (`web/dist`).
        #[arg(long)]
        web_dir: PathBuf,
        #[arg(long, default_value = "live")]
        source: String,
        #[arg(long, default_value = "xlqy-server")]
        unit: String,
        #[arg(long, default_value = "/var/lib/xlqy/save.sqlite3")]
        save: String,
        #[arg(long, default_value_t = 300)]
        interval_secs: u32,
        /// Local time zone of the figures, minutes east of UTC (Beijing: 480).
        #[arg(long, default_value_t = 480)]
        tz_offset_minutes: i32,
        #[arg(long, default_value_t = 30)]
        chart_days: i64,
        /// First run only: where the live source's journal starts.
        #[arg(long)]
        since: Option<String>,
    },
    Ingest {
        #[command(flatten)]
        remote: Remote,
        #[arg(long)]
        source: String,
        #[arg(long, default_value = "xlqy-server")]
        unit: String,
        #[arg(long)]
        since: Option<String>,
        #[arg(long)]
        until: Option<String>,
    },
    Snapshot {
        #[command(flatten)]
        remote: Remote,
        #[arg(long, default_value = "/var/lib/xlqy/save.sqlite3")]
        save: String,
    },
    Report {
        #[arg(long)]
        out: PathBuf,
        #[arg(long, default_value_t = 480)]
        tz_offset_minutes: i32,
    },
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
    let cli = Cli::parse();
    if let Some(parent) = cli.db.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    let store = Mutex::new(Store::open(&cli.db)?);
    match cli.command {
        Command::Serve { remote, bind, web_dir, source, unit, save, interval_secs, tz_offset_minutes, chart_days, since } => {
            anyhow::ensure!(web_dir.join("index.html").is_file(), "{} has no index.html: build web/ first", web_dir.display());
            let has_cursor = store.lock().unwrap().cursor(&source)?.is_some();
            if !has_cursor {
                let since = since.context("the live source has no cursor yet: give --since for the first run")?;
                let added = collect::ingest(&store, &remote.ssh(), &source, &unit, now_ms(), Some(&since), None).await?;
                tracing::info!(added, "first ingest");
            }
            let status = App::load_status(&store.lock().unwrap(), interval_secs)?;
            let app = Arc::new(App {
                store,
                status: Mutex::new(status),
                web_dir,
                tz_offset_minutes,
                chart_days,
                collector: Some(Collector { remote: remote.ssh(), source, unit, save_path: save }),
                collecting: tokio::sync::Mutex::new(()),
            });
            let collector = app.clone();
            tokio::spawn(async move {
                let mut tick = tokio::time::interval(Duration::from_secs(u64::from(interval_secs)));
                tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
                loop {
                    tick.tick().await;
                    collector.collect(true).await;
                }
            });
            let listener = tokio::net::TcpListener::bind(bind).await.with_context(|| format!("bind {bind}"))?;
            tracing::info!("serving http://{bind}/");
            axum::serve(listener, web::router(app))
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await?;
        }
        Command::Ingest { remote, source, unit, since, until } => {
            let added =
                collect::ingest(&store, &remote.ssh(), &source, &unit, now_ms(), since.as_deref(), until.as_deref()).await?;
            println!("{source}: {added} new events");
        }
        Command::Snapshot { remote, save } => {
            let count = collect::snapshot(&store, &remote.ssh(), &save, now_ms()).await?;
            println!("{count} characters");
        }
        Command::Report { out, tz_offset_minutes } => {
            let status = App::load_status(&store.lock().unwrap(), 0)?;
            let app = App {
                store,
                status: Mutex::new(status),
                web_dir: PathBuf::new(),
                tz_offset_minutes,
                chart_days: 30,
                collector: None,
                collecting: tokio::sync::Mutex::new(()),
            };
            std::fs::write(&out, app.report(now_ms())?)?;
            println!("wrote {}", out.display());
        }
    }
    Ok(())
}
