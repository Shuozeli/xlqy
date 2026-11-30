//! xlqy3-server — game server main entry point.

use anyhow::Result;
use clap::Parser;
use std::path::PathBuf;
use xlqy3_server::{run_server, ServerConfig};

#[derive(Parser, Debug)]
#[command(name = "xlqy3-server")]
struct Args {
    #[arg(long, default_value = "0.0.0.0:7003")]
    ws_plain_bind: String,
    /// Private Unix-domain HTTP/WebSocket endpoint for desktop-local solo.
    /// Replaces `--ws-plain-bind` when given (native client path).
    #[cfg(unix)]
    #[arg(long, requires = "desktop_local")]
    ws_unix_socket: Option<PathBuf>,
    #[arg(long, default_value = "../../../data")]
    data: PathBuf,
    #[arg(
        long,
        env = "XLQY_REDIS_URL",
        default_value = "redis://127.0.0.1:6379/0#xlqy3"
    )]
    redis_url: String,
    /// Serve the complete game over one binary WebSocket/typed-resource port.
    /// The desktop launcher owns this child process and requests shutdown
    /// over stdin.
    #[arg(long, default_value_t = false)]
    desktop_local: bool,
    /// Standalone install accounts: login needs an existing account and the
    /// right password; accounts are created only by explicit registration.
    #[arg(long, requires = "desktop_local", default_value_t = false)]
    strict_accounts: bool,
    #[arg(long, env = "XLQY_DEBUG_SIMULATION", default_value_t = false)]
    debug_simulation: bool,
    #[arg(long)]
    debug_clock_unix_ms: Option<u64>,
    #[arg(long)]
    debug_start_paused: bool,
    #[arg(long)]
    debug_random_seed: Option<u64>,
    /// One-time maintenance: give every existing character the maxed starter
    /// sect mount, then exit (docs/new-character-starter-pack.md). Run with
    /// the server stopped against its local SQLite storage URL.
    #[arg(long, default_value_t = false)]
    backfill_starter_mount: bool,
    /// With `--backfill-starter-mount`: print the summary, write nothing.
    #[arg(long, requires = "backfill_starter_mount", default_value_t = false)]
    dry_run: bool,
    /// Build step: write the static login catalogue assets
    /// (`<dir>/catalogue/<locale>.fbs`) from `--data`, then exit. Pass the
    /// `assets/` directory the web export and the desktop content copy.
    #[arg(long)]
    export_catalogue: Option<PathBuf>,
}

fn main() -> Result<()> {
    // The authoritative command transaction is intentionally one async state
    // machine so rollback cannot leak partial world/storage mutations. Give
    // Tokio workers enough stack to construct its boxed future; the default
    // 2 MiB stack can overflow before the first command branch is polled.
    tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .thread_stack_size(16 * 1024 * 1024)
        .build()?
        .block_on(async_main())
}

async fn async_main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(std::env::var("RUST_LOG").unwrap_or_else(|_| "info".into()))
        .init();
    let args = Args::parse();
    if args.backfill_starter_mount {
        let summary =
            xlqy3_server::backfill_starter_mount(&args.redis_url, &args.data, args.dry_run)?;
        print!("{summary}");
        return Ok(());
    }
    if let Some(assets) = &args.export_catalogue {
        for (path, hash, bytes) in xlqy3_server::export_catalogue_assets(&args.data, assets)? {
            println!("{} {hash:016x} {bytes}", path.display());
        }
        return Ok(());
    }
    xlqy3_server::set_strict_accounts(args.strict_accounts);
    run_server(ServerConfig {
        ws_plain_bind: args.ws_plain_bind,
        #[cfg(unix)]
        ws_unix_socket: args.ws_unix_socket,
        data: args.data,
        redis_url: args.redis_url,
        desktop_local: args.desktop_local,
        debug_simulation: args.debug_simulation,
        debug_clock_unix_ms: args.debug_clock_unix_ms,
        debug_start_paused: args.debug_start_paused,
        debug_random_seed: args.debug_random_seed,
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_local_accepts_an_explicit_game_listener() {
        // Arrange
        let argv = [
            "server",
            "--desktop-local",
            "--ws-plain-bind",
            "100.64.0.1:16970",
        ];

        // Act
        let args = Args::try_parse_from(argv).expect("valid desktop-local arguments");

        // Assert
        assert!(args.desktop_local);
        assert_eq!(args.ws_plain_bind, "100.64.0.1:16970");
    }

    #[cfg(unix)]
    #[test]
    fn private_unix_socket_requires_desktop_local_mode() {
        // Arrange
        let socket = "/private/tmp/xlqy-cli-test/game.sock";

        // Act
        let desktop =
            Args::try_parse_from(["server", "--desktop-local", "--ws-unix-socket", socket]);
        let dedicated = Args::try_parse_from(["server", "--ws-unix-socket", socket]);

        // Assert
        assert_eq!(desktop.unwrap().ws_unix_socket, Some(PathBuf::from(socket)));
        assert!(dedicated.is_err());
    }

    #[test]
    fn dry_run_requires_the_backfill_command() {
        // Arrange
        let backfill = ["server", "--backfill-starter-mount", "--dry-run"];
        let alone = ["server", "--dry-run"];

        // Act
        let accepted = Args::try_parse_from(backfill);
        let rejected = Args::try_parse_from(alone);

        // Assert
        let accepted = accepted.expect("backfill dry run");
        assert!(accepted.backfill_starter_mount && accepted.dry_run);
        assert!(rejected.is_err());
    }
}
