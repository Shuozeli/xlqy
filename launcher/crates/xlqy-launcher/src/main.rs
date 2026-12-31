//! XLQY launcher (Tauri 2) — Phase 2 MVP.
//!
//! * `xlqy-launcher` — Chinese UI: install location, progress (bytes, speed,
//!   ETA), 开始游戏 / 检查更新 / 验证并修复 (docs/installer-launcher-design.md §4.3).
//! * `xlqy-launcher cli <command> ...` — headless front-end over the same
//!   core code (`xlqy_launcher_core::cli`), no window.
//! * `xlqy-launcher --selftest <dir> [--settings <file>]` — hidden window:
//!   CJK rendering check plus a UI check (labels + live `get_state`), writes
//!   `<dir>/cjk.png` and `<dir>/report.txt`, exits 0 pass / 1 fail / 2 timeout.
//!
//! * Setup mode (design §4.2): run from anywhere but the per-user install
//!   location (a downloaded `XLQY-Setup`), the window shows the install
//!   location (更改… opens the folder picker, design §4.10); 安装 installs the launcher,
//!   shortcuts and uninstall entry, then starts the installed launcher with
//!   `--continue-install` (which installs the game) and exits.
//!   `--portable` (or `XLQY_LAUNCHER_PORTABLE=1`) disables setup mode.
//! * `--continue-install --file <pack>...`: the same from files that the player
//!   chose in the Setup or that lay beside it (`files.rs`, docs/file-packs.md).
//! * `--post-update`: started by a self-update; removes the swapped-out copy.
//! * `--plain-window`: the page is drawn without the graphics card, after a
//!   start whose window stayed empty (`page_watch.rs`).
//! * `--uninstall [--quiet]`: Windows "应用和功能" entry; asks, asks whether
//!   to keep the saves (yes by default; `--quiet` keeps them), removes the
//!   game wherever it was installed or moved to, reports.
//!
//! Before any window is created the WebView2 runtime is checked
//! (`xlqy_launcher_core::webview2`); a missing runtime is handled with a
//! native Chinese dialog instead of WebView2's English "Error" box.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod files;
mod page_watch;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, Manager, State, WebviewUrl, WebviewWindowBuilder};

/// The page's own background (ui/style.css), shown until the page is there.
const BACKGROUND: tauri::window::Color = tauri::window::Color(0x1d, 0x1a, 0x24, 0xff);

struct SelfTest(Option<PathBuf>);

#[tauri::command]
fn app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
fn selftest_enabled(st: State<'_, SelfTest>) -> bool {
    st.0.is_some()
}

#[tauri::command]
fn selftest_png(st: State<'_, SelfTest>, request: Request<'_>) -> Result<(), String> {
    let dir = st.0.as_ref().ok_or("selftest disabled")?;
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err("expected raw PNG bytes".into());
    };
    std::fs::write(dir.join("cjk.png"), bytes).map_err(|e| e.to_string())
}

/// Self-test only: the clipboard text (to check 复制日志 and restore the
/// user's clipboard afterwards).
#[tauri::command]
fn selftest_clipboard_read(app: AppHandle, st: State<'_, SelfTest>) -> Result<String, String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    st.0.as_ref().ok_or("selftest disabled")?;
    app.clipboard().read_text().map_err(|e| e.to_string())
}

#[tauri::command]
fn selftest_clipboard_write(app: AppHandle, st: State<'_, SelfTest>, text: String) -> Result<(), String> {
    use tauri_plugin_clipboard_manager::ClipboardExt;
    st.0.as_ref().ok_or("selftest disabled")?;
    app.clipboard().write_text(text).map_err(|e| e.to_string())
}

#[tauri::command]
fn selftest_report(app: AppHandle, st: State<'_, SelfTest>, ok: bool, report: String) {
    if let Some(dir) = st.0.as_ref() {
        let _ = std::fs::write(dir.join("report.txt"), &report);
        println!("{report}");
        app.exit(if ok { 0 } else { 1 });
    }
}

fn arg_value(name: &str) -> Option<String> {
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        if a == name {
            return Some(args.next().unwrap_or_else(|| ".".into()));
        }
    }
    None
}

/// `xlqy-launcher cli ...`: attach to the parent console on Windows (the
/// release exe is a GUI-subsystem binary) and run the headless front-end.
fn run_cli(args: &[String]) -> ! {
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
    std::process::exit(xlqy_launcher_core::cli::run(args));
}

fn has(flag: &str) -> bool {
    std::env::args().skip(1).any(|a| a == flag)
}

/// `--uninstall`: confirm, ask about the saves (keep is the default
/// answer), remove, report (no window). `--quiet` keeps the saves.
fn run_uninstall(quiet: bool) -> ! {
    use xlqy_launcher_core::{error::zh_message, i18n, paths::InstallPaths, settings, setup, shell};
    let paths = InstallPaths::detect();
    // The player's 界面语言, else the system language (read before removal).
    let chosen = settings::load(&paths.settings_file()).unwrap_or_default();
    let locale = i18n::effective_locale(&chosen).to_owned();
    let title = i18n::t(&locale, shell::DISPLAY_NAME);
    let confirm = i18n::t(&locale, "确定要卸载仙侣奇缘2吗？\n游戏和启动器会被删除。");
    if !quiet && !shell::message_box(title, confirm, true) {
        std::process::exit(1);
    }
    let keep = i18n::t(
        &locale,
        "要保留存档吗？\n选“是”保留存档（推荐），以后重新安装还能继续玩。\n选“否”会永久删除存档，无法恢复。",
    );
    let delete_saves = !quiet && !shell::message_box(title, keep, true);
    let code = match setup::uninstall(&paths, &setup::UninstallOptions { delete_saves }) {
        Ok(_) => {
            if !quiet {
                let done = if delete_saves { "仙侣奇缘2 已卸载，存档也已删除。" } else { "仙侣奇缘2 已卸载。存档仍保留在本机。" };
                shell::message_box(title, i18n::t(&locale, done), false);
            }
            0
        }
        Err(e) => {
            if !quiet {
                xlqy_launcher_core::logfile::write(&format!("uninstall failed: {e:#}"));
                let reason = zh_message(&e);
                let reason = i18n::t(&locale, &reason).to_owned();
                let text = format!("{}\n\n{}", i18n::tf(&locale, "卸载失败：{}", &reason), i18n::log_file_line(&locale));
                shell::message_box(title, &text, false);
            }
            xlqy_launcher_core::error::kind_of(&e).exit_code()
        }
    };
    std::process::exit(code);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(String::as_str) == Some("cli") {
        run_cli(&args[1..]);
    }
    if has("--uninstall") {
        run_uninstall(has("--quiet"));
    }
    let paths = xlqy_launcher_core::paths::InstallPaths::detect();
    if has("--post-update") {
        let _ = xlqy_launcher_core::selfupdate::post_update(&paths);
    }
    let selftest = arg_value("--selftest").map(PathBuf::from);
    let portable = has("--portable") || std::env::var_os("XLQY_LAUNCHER_PORTABLE").is_some();
    let installed = std::env::current_exe().is_ok_and(|e| paths.is_installed_exe(&e));
    let mode = if selftest.is_none() && !portable && !installed {
        app::Mode::Setup
    } else if has("--continue-install") {
        app::Mode::ContinueInstall
    } else {
        app::Mode::Normal
    };
    if let Err(code) = xlqy_launcher_core::webview2::ensure_before_window(selftest.is_none()) {
        std::process::exit(code);
    }
    if let Some(dir) = &selftest {
        std::fs::create_dir_all(dir).expect("create selftest dir");
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(60));
            eprintln!("selftest: timeout");
            std::process::exit(2);
        });
    }
    let visible = selftest.is_none();
    let plain = has(page_watch::PLAIN);
    let settings_override = arg_value("--settings")
        .or_else(|| std::env::var("XLQY_LAUNCHER_SETTINGS").ok())
        .map(PathBuf::from);

    tauri::Builder::default()
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(tauri_plugin_dialog::init())
        .manage(SelfTest(selftest))
        .invoke_handler(tauri::generate_handler![
            app_version,
            selftest_enabled,
            selftest_png,
            selftest_report,
            selftest_clipboard_read,
            selftest_clipboard_write,
            app::get_state,
            app::get_diagnostics,
            app::copy_logs,
            app::open_log_folder,
            app::pick_folder,
            app::check_install_dir,
            app::start_setup,
            app::move_game_dir,
            app::uninstall_game,
            app::set_locale,
            app::check_update,
            app::install_or_update,
            app::verify_repair,
            app::launch_game,
            app::restart_launcher,
            app::cancel,
            files::pick_files,
            files::install_files,
            files::answer_files
        ])
        .setup(move |app| {
            // Self-test: no Dock icon and no focus steal on macOS.
            #[cfg(target_os = "macos")]
            if !visible {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            }
            let settings_path = match settings_override.clone() {
                Some(p) => p,
                None => paths.settings_file(),
            };
            let state = app::AppState::new(settings_path, mode, paths.clone());
            // The native title follows the launcher language (the page's
            // `document.title` does not reach the window); `set_locale`
            // updates it when the player switches.
            let locale = state.locale();
            let title = app::window_title(mode, &locale);
            let alive = state.page.clone();
            if visible {
                state.startup();
            }
            app.manage::<Arc<app::AppState>>(state);
            let mut window = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()));
            if plain {
                window = page_watch::draw_plain(app.handle(), window);
            }
            window
                .title(title)
                .inner_size(760.0, 520.0)
                .resizable(false)
                .visible(visible)
                .background_color(BACKGROUND)
                .build()?;
            if visible {
                page_watch::watch(app.handle().clone(), alive, plain, locale);
            }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running xlqy-launcher");
}
