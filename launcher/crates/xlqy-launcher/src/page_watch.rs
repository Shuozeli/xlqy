//! Watches whether the window's page comes to life.
//!
//! The window is one web page. When its engine cannot start (WebView2 with a
//! broken graphics driver, a damaged runtime, a program that blocks it) the
//! window stays empty for ever and cannot say why: everything it could say is
//! part of the page. So a thread waits for the page's first command and asks
//! with a native box when none comes.
//!
//! The answer 是 starts the launcher once more with [`PLAIN`]: the page is then
//! drawn without the graphics card. That way is not kept, the next start tries
//! the card again.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, Runtime, WebviewWindowBuilder};
use xlqy_launcher_core::{diagnostics, i18n, logfile, shell};

/// This start draws the page without the graphics card.
pub const PLAIN: &str = "--plain-window";
/// A slow computer needs several seconds for the first page after a restart.
const PATIENCE: Duration = Duration::from_secs(15);
const LOOK: Duration = Duration::from_millis(250);

/// wry's own arguments (a window that passes any loses them) and no graphics
/// card.
const PLAIN_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu --disable-gpu-compositing";

const FIRST: &str = "启动器的窗口没有显示出来。\n\n点「是」：重新打开，这次不用显卡来画窗口。\n点「否」：打开日志文件夹，窗口继续等。";
const AGAIN: &str = "启动器的窗口还是没有显示出来。请依次试试：\n1. 重启电脑，再打开启动器。\n2. 更新 Microsoft Edge 和显卡驱动。\n3. 看看杀毒软件是不是拦住了启动器。\n\n还是不行，请把日志发到玩家群。点「确定」打开日志文件夹。";

/// Set by the page's first command.
#[derive(Clone, Default)]
pub struct PageAlive(Arc<AtomicBool>);

impl PageAlive {
    /// `true` the first time only.
    pub fn seen(&self) -> bool {
        !self.0.swap(true, Ordering::Relaxed)
    }

    fn is(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }

    /// Wait up to `patience`; whether the page lives.
    fn within(&self, patience: Duration, look: Duration) -> bool {
        let start = Instant::now();
        while !self.is() {
            if start.elapsed() >= patience {
                return false;
            }
            std::thread::sleep(look);
        }
        true
    }
}

/// What to do about a page that did not come.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    /// Start again without the graphics card.
    Plain,
    /// Show where the log is.
    Log,
    /// The page came while the box was open.
    Nothing,
}

/// `yes`: the answer to [`FIRST`].
fn step(plain: bool, yes: bool, alive: bool) -> Step {
    match (alive, plain, yes) {
        (true, _, _) => Step::Nothing,
        (false, false, true) => Step::Plain,
        _ => Step::Log,
    }
}

/// This start's arguments with [`PLAIN`] added.
fn plain_arguments(args: impl Iterator<Item = String>) -> Vec<String> {
    args.filter(|a| a != PLAIN).chain([PLAIN.to_owned()]).collect()
}

/// Windows with other browser arguments need a data folder of their own.
fn plain_data(local: &Path) -> PathBuf {
    local.join("without-gpu")
}

/// The window's builder for a start with [`PLAIN`].
pub fn draw_plain<'a, R: Runtime, M: Manager<R>>(app: &AppHandle<R>, window: WebviewWindowBuilder<'a, R, M>) -> WebviewWindowBuilder<'a, R, M> {
    let window = window.additional_browser_args(PLAIN_ARGS);
    match app.path().app_local_data_dir() {
        Ok(local) => window.data_directory(plain_data(&local)),
        Err(_) => window,
    }
}

/// Watch the page of this start. The box exists on Windows only; elsewhere
/// the log says it.
pub fn watch(app: AppHandle, alive: PageAlive, plain: bool, locale: String) {
    std::thread::spawn(move || {
        if alive.within(PATIENCE, LOOK) {
            return;
        }
        logfile::write(&format!("ui: the page did not start within {} s (plain: {plain})", PATIENCE.as_secs()));
        if !cfg!(windows) {
            return;
        }
        let title = i18n::t(&locale, shell::DISPLAY_NAME);
        let yes = shell::message_box(title, i18n::t(&locale, if plain { AGAIN } else { FIRST }), !plain);
        match step(plain, yes, alive.is()) {
            Step::Nothing => {}
            Step::Log => {
                let _ = diagnostics::open_folder(&logfile::log_dir());
            }
            Step::Plain => start_plain(&app),
        }
    });
}

fn start_plain(app: &AppHandle) {
    logfile::write("ui: starting again without the graphics card");
    let started = std::env::current_exe()
        .and_then(|exe| std::process::Command::new(exe).args(plain_arguments(std::env::args().skip(1))).spawn());
    match started {
        Ok(_) => app.exit(0),
        Err(e) => logfile::write(&format!("ui: could not start again: {e}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_that_answers_ends_the_wait_and_counts_as_new_once() {
        // Arrange
        let alive = PageAlive::default();

        // Act
        let before = alive.within(Duration::ZERO, Duration::ZERO);
        let news = [alive.seen(), alive.seen()];
        let after = alive.within(Duration::ZERO, Duration::ZERO);

        // Assert
        assert_eq!((before, news, after), (false, [true, false], true));
    }

    #[test]
    fn yes_draws_without_the_card_once_and_a_late_page_needs_nothing() {
        // Arrange
        let cases = [(false, true, false), (false, false, false), (true, true, false), (false, true, true)];

        // Act
        let steps = cases.map(|(plain, yes, alive)| step(plain, yes, alive));

        // Assert
        assert_eq!(steps, [Step::Plain, Step::Log, Step::Log, Step::Nothing]);
    }

    #[test]
    fn the_new_start_keeps_its_arguments() {
        // Arrange
        let args = ["--continue-install", PLAIN, "--file", "a.xlqy"].map(String::from);

        // Act
        let next = plain_arguments(args.into_iter());

        // Assert
        assert_eq!(next, ["--continue-install", "--file", "a.xlqy", PLAIN]);
    }
}
