//! The native desktop client's shell: the jobs of `desktop/electron`, in the
//! game's own process. See docs/design/native-desktop.md.
//!
//! File names, locks, arguments and environment variables are the same as
//! the Electron shell's, so the launcher and both clients understand each
//! other.

mod command_line;
mod console_capture;
mod content;
mod instance;
mod inuse;
#[cfg(windows)]
mod local_time;
mod lock;
mod logs;
mod messages;
mod mode;
mod paths;
mod priority;
mod server;
mod session;
mod store;

pub use command_line::{relaunch_args, Environment};
pub use content::{resolve_content, Content};
pub use instance::{claim_instance, Instance, MAX_INSTANCES};
pub use inuse::InUse;
#[cfg(windows)]
pub use local_time::local_time_of_day;
pub use logs::{log_directory, RotatingLog};
pub use messages::{localized, server_exited, startup_failed, system_is_chinese, window_title};
pub use mode::{locale_choice, play_mode, PlayMode};
pub use paths::{user_data_directory, Platform, TRIAL_NAME};
pub use priority::raise_this_thread;
pub use server::{free_port, GameServer, ServerSpec};
pub use session::{DesktopShell, LocalServer, ShellSettings};
pub use store::{SettingsStore, StoredValue};

/// A startup problem, already worded for the player (Chinese).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShellError(pub String);

impl std::fmt::Display for ShellError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for ShellError {}
