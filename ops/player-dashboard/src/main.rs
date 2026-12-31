//! `xlqy-player-dashboard`: read-only player activity dashboard.
//!
//! * `serve` follows the server's journal live, reads the save, the 日志
//!   beside it and the players' feedback every `--poll-secs`, and serves the page,
//!   `/api/report`, the `/api/live` WebSocket, `/api/player/...` and
//!   `/api/feedback` on `--bind` (a private network address).
//! * `ingest` fetches journal lines once (`--since`/`--until` for a backfill
//!   of a previous host; a bounded backfill keeps the live cursor).
//! * `poll` reads the save and the 日志 once (`--full` re-reads every save).
//! * `report` writes the current report to a file.
//!
//! `--ssh` is the SSH command prefix for the game host, e.g. `ssh game-host`;
//! connection sharing (`-o ControlMaster=auto ...`) keeps the frequent polls
//! cheap. Give journal times in UTC with the `UTC` suffix: `journalctl`
//! otherwise reads them in the host's time zone.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result};
use clap::{Args, Parser, Subcommand};
use xlqy_player_dashboard::collect::{self, Ssh};
use xlqy_player_dashboard::{event_log, feedback};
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
    /// Seconds before a one-off remote command is stopped.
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

#[derive(Args, Clone)]
struct SaveArgs {
    /// The game's SQLite save on the host. The 日志 is `<save
    /// name>.event_log.sqlite3` in the same folder.
    #[arg(long, default_value = "/var/lib/xlqy/save.sqlite3")]
    save: String,
    /// The account the game server runs as. The save is read as this account
    /// (`setpriv`, so the SSH login must be root); a read as root can make the
    /// server's next write fail. Empty when the SSH login is that account.
    #[arg(long, default_value = "xlqy")]
    save_owner: String,
}

impl SaveArgs {
    fn save(&self) -> collect::Save {
        collect::Save {
            path: self.save.clone(),
            owner: Some(self.save_owner.clone()).filter(|owner| !owner.is_empty()),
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
        #[command(flatten)]
        save: SaveArgs,
        /// The players' feedback on the host; without it, `feedback.sqlite3`
        /// in the folder of `--save`. Read as `--save-owner`.
        #[arg(long)]
        feedback: Option<String>,
        /// How often the save, the 日志 and the feedback are read.
        #[arg(long, default_value_t = 10)]
        poll_secs: u32,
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
    Poll {
        #[command(flatten)]
        remote: Remote,
        #[command(flatten)]
        save: SaveArgs,
        /// Re-read every character, not only those whose save changed.
        #[arg(long)]
        full: bool,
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
    let store = Store::open(&cli.db)?;
    match cli.command {
        Command::Serve { remote, bind, web_dir, source, unit, save, feedback, poll_secs, tz_offset_minutes, chart_days, since } => {
            anyhow::ensure!(web_dir.join("index.html").is_file(), "{} has no index.html: build web/ first", web_dir.display());
            let store = Mutex::new(store);
            let has_cursor = store.lock().unwrap().cursor(&source)?.is_some();
            if !has_cursor {
                let since = since.context("the live source has no cursor yet: give --since for the first run")?;
                let added = collect::ingest(&store, &remote.ssh(), &source, &unit, now_ms(), Some(&since), None).await?;
                tracing::info!(added, "first ingest");
            }
            let store = store.into_inner().unwrap();
            let feedback = feedback.unwrap_or_else(|| feedback::beside_the_save(&save.save));
            let collector = Collector { remote: remote.ssh(), source, unit, save: save.save(), feedback };
            let app = Arc::new(App::new(store, web_dir, tz_offset_minutes, chart_days, Some(collector), poll_secs)?);
            tokio::spawn(app.clone().run_poll());
            tokio::spawn(app.clone().run_feedback());
            tokio::spawn(app.clone().run_follow());
            let listener = tokio::net::TcpListener::bind(bind).await.with_context(|| format!("bind {bind}"))?;
            tracing::info!("serving http://{bind}/");
            axum::serve(listener, web::router(app))
                .with_graceful_shutdown(async {
                    let _ = tokio::signal::ctrl_c().await;
                })
                .await?;
        }
        Command::Ingest { remote, source, unit, since, until } => {
            let store = Mutex::new(store);
            let added =
                collect::ingest(&store, &remote.ssh(), &source, &unit, now_ms(), since.as_deref(), until.as_deref()).await?;
            println!("{source}: {added} new events");
        }
        Command::Poll { remote, save, full } => {
            let store = Mutex::new(store);
            let (remote, save) = (remote.ssh(), save.save());
            let applied = collect::poll(&store, &remote, &save, full).await?;
            println!("{} characters changed, {} removed", applied.characters, applied.removed);
            loop {
                let read = event_log::read(&store, &remote, &save, true, now_ms()).await?;
                println!("{} new 日志 entries", read.entries);
                if !read.more {
                    break;
                }
            }
        }
        Command::Report { out, tz_offset_minutes } => {
            let app = App::new(store, PathBuf::new(), tz_offset_minutes, 30, None, 0)?;
            std::fs::write(&out, app.report(now_ms())?)?;
            println!("wrote {}", out.display());
        }
    }
    Ok(())
}
