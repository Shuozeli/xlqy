//! The small values the web client keeps in `localStorage`, as files in the
//! window's own `<user data>/native/` directory. The text of each value is
//! the same as in `localStorage`, so they can be copied over as they are.

//!
//! They are read once at the start. After that the game's thread only
//! touches memory; a thread of their own writes the files.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Mutex;
use std::thread::JoinHandle;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StoredValue {
    /// `xlqy.options`
    Options,
    /// `xlqy.locale`
    Locale,
    /// `xlqy.remembered-account`
    Account,
    /// `xlqy.remembered-login`: account, character and resume token.
    Login,
    /// `xlqy.chat`: how the player set up the chat window.
    Chat,
    /// `xlqy.chat-history`: the talk of the last seven days.
    ChatHistory,
}

impl StoredValue {
    const ALL: [Self; 6] = [
        Self::Options,
        Self::Locale,
        Self::Account,
        Self::Login,
        Self::Chat,
        Self::ChatHistory,
    ];

    fn file_name(self) -> &'static str {
        match self {
            Self::Options => "options.ini",
            Self::Locale => "locale",
            Self::Account => "account",
            Self::Login => "login",
            Self::Chat => "chat.ini",
            Self::ChatHistory => "chat-history",
        }
    }
}

/// A value and its new text; `None` forgets it.
type Change = (StoredValue, Option<String>);

#[derive(Debug)]
pub struct SettingsStore {
    values: Mutex<HashMap<StoredValue, String>>,
    writer: Mutex<Option<(Sender<Change>, JoinHandle<()>)>>,
}

impl SettingsStore {
    pub fn new(user_data: &Path) -> Self {
        let files = Files {
            directory: user_data.join("native"),
        };
        let values = StoredValue::ALL
            .into_iter()
            .filter_map(|value| Some((value, files.load(value)?)))
            .collect();
        let (changes, received) = channel();
        let writer = std::thread::spawn(move || files.write_all(&received));
        Self {
            values: Mutex::new(values),
            writer: Mutex::new(Some((changes, writer))),
        }
    }

    pub fn load(&self, value: StoredValue) -> Option<String> {
        self.values.lock().unwrap().get(&value).cloned()
    }

    /// Keep `text`, or forget the value with `None`. Does not wait for the
    /// disk.
    pub fn store(&self, value: StoredValue, text: Option<&str>) {
        let mut values = self.values.lock().unwrap();
        if values.get(&value).map(String::as_str) == text {
            return;
        }
        match text {
            Some(text) => values.insert(value, text.to_owned()),
            None => values.remove(&value),
        };
        if let Some((changes, _)) = &*self.writer.lock().unwrap() {
            let _ = changes.send((value, text.map(str::to_owned)));
        }
    }

    /// Wait until everything is written: the game is closing.
    pub fn finish(&self) {
        if let Some((changes, writer)) = self.writer.lock().unwrap().take() {
            drop(changes);
            let _ = writer.join();
        }
    }
}

struct Files {
    directory: PathBuf,
}

impl Files {
    fn write_all(&self, changes: &Receiver<Change>) {
        while let Ok(change) = changes.recv() {
            // Of several changes that wait, only the last of a value counts.
            let waiting: HashMap<_, _> = std::iter::once(change).chain(changes.try_iter()).collect();
            for (value, text) in waiting {
                let written = match text {
                    Some(text) => self.save(value, &text),
                    None => self.remove(value),
                };
                if let Err(error) = written {
                    eprintln!("[shell] {value:?} was not stored: {error}");
                }
            }
        }
    }

    fn load(&self, value: StoredValue) -> Option<String> {
        std::fs::read_to_string(self.path(value)).ok()
    }

    /// Replace the value in one step, so a crash leaves the old or the new
    /// text. A full disk only loses the change, as in a browser.
    fn save(&self, value: StoredValue, text: &str) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.directory)?;
        let target = self.path(value);
        let temporary = target.with_extension("new");
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut file = options.open(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        drop(file);
        std::fs::rename(temporary, target)
    }

    fn remove(&self, value: StoredValue) -> std::io::Result<()> {
        match std::fs::remove_file(self.path(value)) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    fn path(&self, value: StoredValue) -> PathBuf {
        self.directory.join(value.file_name())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A directory of one test, removed when the test ends.
    pub(crate) struct TemporaryDirectory(PathBuf);

    impl TemporaryDirectory {
        pub(crate) fn new(name: &str) -> Self {
            let path =
                std::env::temp_dir().join(format!("xlqy-shell-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        pub(crate) fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TemporaryDirectory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const LOGIN: &str = "xlqy-login-v1\nplayer\n少侠\ntoken";

    #[test]
    fn values_survive_a_restart() {
        // Arrange
        let directory = TemporaryDirectory::new("store");
        let store = SettingsStore::new(directory.path());

        // Act
        for text in ["first", "second", LOGIN] {
            store.store(StoredValue::Login, Some(text));
        }
        let at_once = store.load(StoredValue::Login);
        store.finish();
        let after_a_restart = SettingsStore::new(directory.path()).load(StoredValue::Login);

        // Assert
        assert_eq!(at_once.as_deref(), Some(LOGIN));
        assert_eq!(after_a_restart.as_deref(), Some(LOGIN));
    }

    #[test]
    fn a_forgotten_value_stays_forgotten() {
        // Arrange
        let directory = TemporaryDirectory::new("store-forget");
        let store = SettingsStore::new(directory.path());
        store.store(StoredValue::Account, Some("player"));

        // Act
        store.store(StoredValue::Account, None);
        let at_once = store.load(StoredValue::Account);
        store.finish();

        // Assert
        assert_eq!(at_once, None);
        let restarted = SettingsStore::new(directory.path());
        assert_eq!(restarted.load(StoredValue::Account), None);
    }

    #[cfg(unix)]
    #[test]
    fn only_the_player_can_read_the_stored_login() {
        use std::os::unix::fs::PermissionsExt;
        // Arrange
        let directory = TemporaryDirectory::new("store-mode");
        let store = SettingsStore::new(directory.path());

        // Act
        store.store(StoredValue::Login, Some("token"));
        store.finish();

        // Assert
        let metadata = std::fs::metadata(directory.path().join("native/login")).unwrap();
        assert_eq!(metadata.permissions().mode() & 0o777, 0o600);
    }
}
