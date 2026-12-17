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
    /// The save: one local SQLite file, `sqlite:/absolute/path/save.sqlite3`.
    /// Required to run the server; when unset, the deprecated `XLQY_REDIS_URL`
    /// is read (deployed units still set it, to a SQLite URL).
    #[arg(long, env = "XLQY_STORAGE_URL")]
    storage_url: Option<String>,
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
    #[arg(long, group = "maintenance", default_value_t = false)]
    backfill_starter_mount: bool,
    /// Maintenance: run the login skill repairs on every character, then exit
    /// (docs/new-character-starter-pack.md). Run with the server stopped
    /// against its local SQLite storage URL.
    #[arg(long, group = "maintenance", default_value_t = false)]
    repair_skills: bool,
    /// With `--repair-skills`: also give back the 战斗点 a character is short
    /// of a whole reset (level + 5 × class).
    #[arg(long, requires = "repair_skills", default_value_t = false)]
    restore_fight_points: bool,
    /// With a maintenance command: print the summary, write nothing.
    #[arg(long, requires = "maintenance", default_value_t = false)]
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
    if let Some(assets) = &args.export_catalogue {
        for (path, hash, bytes) in xlqy3_server::export_catalogue_assets(&args.data, assets)? {
            println!("{} {hash:016x} {bytes}", path.display());
        }
        return Ok(());
    }
    let storage_url = resolve_storage_url(
        args.storage_url.clone(),
        std::env::var("XLQY_REDIS_URL").ok(),
    )?;
    if args.backfill_starter_mount {
        let summary = xlqy3_server::backfill_starter_mount(&storage_url, &args.data, args.dry_run)?;
        print!("{summary}");
        return Ok(());
    }
    if args.repair_skills {
        let summary = xlqy3_server::repair_skills(
            &storage_url,
            &args.data,
            args.dry_run,
            args.restore_fight_points,
        )?;
        print!("{summary}");
        return Ok(());
    }
    xlqy3_server::set_strict_accounts(args.strict_accounts);
    run_server(ServerConfig {
        ws_plain_bind: args.ws_plain_bind,
        #[cfg(unix)]
        ws_unix_socket: args.ws_unix_socket,
        data: args.data,
        storage_url,
        desktop_local: args.desktop_local,
        debug_simulation: args.debug_simulation,
        debug_clock_unix_ms: args.debug_clock_unix_ms,
        debug_start_paused: args.debug_start_paused,
        debug_random_seed: args.debug_random_seed,
    })
    .await
}

/// `--storage-url` / `XLQY_STORAGE_URL`, else the deprecated `XLQY_REDIS_URL`.
/// There is no default: a server without a save refuses to start.
fn resolve_storage_url(explicit: Option<String>, legacy: Option<String>) -> Result<String> {
    if let Some(url) = explicit.filter(|url| !url.trim().is_empty()) {
        return Ok(url);
    }
    if let Some(url) = legacy.filter(|url| !url.trim().is_empty()) {
        tracing::warn!("XLQY_REDIS_URL is deprecated; set XLQY_STORAGE_URL instead");
        return Ok(url);
    }
    anyhow::bail!(
        "no storage configured: pass --storage-url or set XLQY_STORAGE_URL to sqlite:/absolute/path/save.sqlite3"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_url_prefers_the_explicit_value_over_the_legacy_variable() {
        // Arrange
        let explicit = Some("sqlite:/srv/new.sqlite3".to_string());
        let legacy = Some("sqlite:/srv/old.sqlite3".to_string());

        // Act
        let url = resolve_storage_url(explicit, legacy).unwrap();

        // Assert
        assert_eq!(url, "sqlite:/srv/new.sqlite3");
    }

    #[test]
    fn storage_url_falls_back_to_the_legacy_variable() {
        // Arrange
        let legacy = Some("sqlite:/srv/save.sqlite3".to_string());

        // Act
        let url = resolve_storage_url(None, legacy).unwrap();

        // Assert
        assert_eq!(url, "sqlite:/srv/save.sqlite3");
    }

    #[test]
    fn missing_storage_url_refuses_to_start() {
        // Arrange
        let explicit = Some("  ".to_string());

        // Act
        let error = resolve_storage_url(explicit, None).unwrap_err();

        // Assert
        assert!(error.to_string().contains("--storage-url"), "{error}");
    }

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
    fn restoring_points_requires_the_skill_repair() {
        // Arrange
        let repair = ["server", "--repair-skills", "--restore-fight-points"];
        let alone = ["server", "--restore-fight-points"];

        // Act
        let accepted = Args::try_parse_from(repair);
        let rejected = Args::try_parse_from(alone);

        // Assert
        assert!(accepted.expect("repair").restore_fight_points);
        assert!(rejected.is_err());
    }

    #[test]
    fn dry_run_requires_a_maintenance_command() {
        // Arrange
        let backfill = ["server", "--backfill-starter-mount", "--dry-run"];
        let repair = ["server", "--repair-skills", "--dry-run"];
        let alone = ["server", "--dry-run"];

        // Act
        let accepted = Args::try_parse_from(backfill);
        let repair = Args::try_parse_from(repair);
        let rejected = Args::try_parse_from(alone);

        // Assert
        let accepted = accepted.expect("backfill dry run");
        assert!(accepted.backfill_starter_mount && accepted.dry_run);
        let repair = repair.expect("repair dry run");
        assert!(repair.repair_skills && repair.dry_run);
        assert!(rejected.is_err());
    }
}
