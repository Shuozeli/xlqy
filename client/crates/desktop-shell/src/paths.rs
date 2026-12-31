//! Where the player's data lives, per system.

use std::path::PathBuf;

use crate::{Environment, ShellError};

/// Data directory name of the trial build. The released Electron client uses
/// `XLQY`; a build only takes that name when it is meant to replace it.
pub const TRIAL_NAME: &str = "XLQY-native-trial";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Windows,
    Other,
}

impl Platform {
    pub const CURRENT: Self = if cfg!(target_os = "macos") {
        Self::MacOs
    } else if cfg!(windows) {
        Self::Windows
    } else {
        Self::Other
    };
}

/// The base data directory: `XLQY_USER_DATA_DIR` (automated checks), else
/// the same place Electron uses for an application called `name`.
pub fn user_data_directory(
    platform: Platform,
    environment: &Environment,
    name: &str,
) -> Result<PathBuf, ShellError> {
    if let Some(explicit) = environment.path("XLQY_USER_DATA_DIR") {
        return Ok(explicit.into());
    }
    let home = || environment.path("HOME").map(PathBuf::from);
    let parent = match platform {
        Platform::MacOs => home().map(|home| home.join("Library/Application Support")),
        Platform::Windows => environment.path("APPDATA").map(PathBuf::from),
        Platform::Other => environment
            .path("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| home().map(|home| home.join(".config"))),
    };
    parent
        .map(|parent| parent.join(name))
        .ok_or_else(|| ShellError("找不到用户数据目录".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_goes_where_electron_keeps_it_for_that_name() {
        // Arrange
        let mac = Environment::from_pairs(&[("HOME", "/home/player")]);
        let windows = Environment::from_pairs(&[("APPDATA", "/roaming")]);

        // Act
        let on_mac = user_data_directory(Platform::MacOs, &mac, TRIAL_NAME).unwrap();
        let on_windows = user_data_directory(Platform::Windows, &windows, "XLQY").unwrap();

        // Assert
        assert_eq!(
            on_mac,
            PathBuf::from("/home/player/Library/Application Support/XLQY-native-trial")
        );
        assert_eq!(on_windows, PathBuf::from("/roaming").join("XLQY"));
    }

    #[test]
    fn an_explicit_directory_wins_and_a_missing_home_is_an_error() {
        // Arrange
        let explicit = Environment::from_pairs(&[("XLQY_USER_DATA_DIR", "/private/check")]);

        // Act
        let chosen = user_data_directory(Platform::MacOs, &explicit, TRIAL_NAME);
        let nowhere = user_data_directory(Platform::Windows, &Environment::default(), TRIAL_NAME);

        // Assert
        assert_eq!(chosen, Ok(PathBuf::from("/private/check")));
        assert!(nowhere.is_err());
    }
}
