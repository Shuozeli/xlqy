use super::*;
use crate::db;

/// A save of `version`, with a character when `character`.
struct Save {
    directory: std::path::PathBuf,
    url: String,
}

impl Save {
    fn missing() -> Self {
        let directory = std::env::temp_dir().join(format!("xlqy-old-{}", uuid::Uuid::new_v4()));
        let url = format!("sqlite:{}", directory.join("save.sqlite3").display());
        Self { directory, url }
    }

    fn of(version: i64, character: bool) -> Self {
        let save = Self::missing();
        db::init_schema(&save.url).unwrap();
        let connection = save.open();
        if character {
            connection
                .execute(
                    "INSERT INTO characters (account, name, data, revision) VALUES ('a', 'b', '{}', 1)",
                    [],
                )
                .unwrap();
        }
        connection
            .pragma_update(None, "user_version", version)
            .unwrap();
        save
    }

    fn open(&self) -> Connection {
        Connection::open(self.directory.join("save.sqlite3")).unwrap()
    }

    fn version(&self) -> i64 {
        self.open()
            .pragma_query_value(None, "user_version", |row| row.get(0))
            .unwrap()
    }
}

impl Drop for Save {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}

#[test]
fn a_save_from_before_3_0_is_refused_and_not_changed() {
    // Arrange
    let save = Save::of(3, true);

    // Act
    let refusal = check(&save.url, false).unwrap_err().to_string();

    // Assert
    assert!(refusal.contains("--upgrade-save"), "{refusal}");
    assert!(refusal.contains("1 characters"), "{refusal}");
    assert_eq!(save.version(), 3);
}

#[test]
fn the_operator_can_ask_for_the_upgrade() {
    // Arrange
    let save = Save::of(3, true);

    // Act
    let allowed = check(&save.url, true);

    // Assert
    assert!(allowed.is_ok(), "{allowed:?}");
}

#[test]
fn a_new_or_empty_save_and_a_3_0_save_open_as_usual() {
    // Arrange
    let saves = [
        Save::missing(),
        Save::of(3, false),
        Save::of(4, true),
        Save::of(5, true),
    ];

    // Act
    let refused: Vec<_> = saves
        .iter()
        .filter_map(|save| check(&save.url, false).err())
        .collect();

    // Assert
    assert!(refused.is_empty(), "{refused:?}");
    assert!(!saves[0].directory.exists(), "looking must create nothing");
}
