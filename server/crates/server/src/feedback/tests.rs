use super::*;

const NOON: u64 = 1_800_000_000_000;

/// A folder of its own for one test, gone with it.
pub(crate) struct NewFolder(pub(crate) PathBuf);

impl NewFolder {
    pub(crate) fn make() -> Self {
        let path = std::env::temp_dir().join(format!("xlqy-feedback-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for NewFolder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn desk(folder: &Path) -> FeedbackDesk {
    FeedbackDesk {
        open: Some(Open {
            file: Arc::new(folder.join(FILE_NAME)),
            rules: FeedbackRules {
                max_chars: 10,
                gap: std::time::Duration::from_secs(30),
                per_day: 2,
            },
        }),
        ..FeedbackDesk::default()
    }
}

fn report(text: &str) -> Report {
    Report {
        at_ms: NOON,
        account: "acct".into(),
        character: "云游侠".into(),
        level: 12,
        map: "map_a".into(),
        x: 3,
        y: 4,
        text: text.into(),
        details: "电脑版 3.0.2".into(),
    }
}

#[test]
fn an_account_waits_between_two_and_stops_at_the_daily_number() {
    // Arrange
    let folder = NewFolder::make();
    let mut desk = desk(&folder.0);
    let times = [0, 29_000, 30_000, 90_000, 86_400_000];

    // Act
    let answers = times.map(|after| desk.admit("acct", "打不开", NOON + after).err());

    // Assert
    use FeedbackResult::{DailyLimit, TooSoon};
    assert_eq!(answers, [None, Some(TooSoon), None, Some(DailyLimit), None]);
}

#[test]
fn accounts_do_not_use_up_each_others_number() {
    // Arrange
    let folder = NewFolder::make();
    let mut desk = desk(&folder.0);
    desk.admit("one", "甲", NOON).unwrap();

    // Act
    let other = desk.admit("two", "乙", NOON);

    // Assert
    assert!(other.is_ok());
}

#[test]
fn an_empty_or_long_text_is_refused_and_does_not_count() {
    // Arrange
    let folder = NewFolder::make();
    let mut desk = desk(&folder.0);

    // Act
    let refused = ["", "一二三四五六七八九十一"].map(|text| desk.admit("acct", text, NOON).err());
    let next = desk.admit("acct", "一二三四五六七八九十", NOON);

    // Assert
    assert_eq!(refused, [Some(FeedbackResult::Unsuitable); 2]);
    assert!(next.is_ok());
}

#[test]
fn one_that_was_not_kept_may_be_sent_again_at_once() {
    // Arrange
    let folder = NewFolder::make();
    let mut desk = desk(&folder.0);
    desk.admit("acct", "甲", NOON).unwrap();

    // Act
    desk.give_back("acct");
    let again = desk.admit("acct", "甲", NOON + 1);

    // Assert
    assert!(again.is_ok());
}

#[test]
fn the_single_player_game_keeps_none() {
    // Act
    let answer = FeedbackDesk::default().admit("acct", "甲", NOON);

    // Assert
    assert_eq!(answer.err(), Some(FeedbackResult::SinglePlayer));
}

#[test]
fn reports_are_kept_in_order_in_a_file_only_the_server_reads() {
    // Arrange
    let folder = NewFolder::make();
    let file = folder.0.join(FILE_NAME);
    let sent = [report("第一条"), report("第二条'); DROP TABLE feedback;--")];

    // Act
    let numbers = sent.clone().map(|report| store::add(&file, &report).unwrap());
    let kept = store::all(&file).unwrap();

    // Assert
    assert_eq!(numbers, [1, 2]);
    assert_eq!(kept, sent);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&file).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn the_file_is_beside_the_save() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

    // Act
    let desk = FeedbackDesk::beside_the_save(&data, "sqlite:/srv/game/save.sqlite3").unwrap();

    // Assert
    let file = desk.open.unwrap().file;
    assert_eq!(file.as_path(), Path::new("/srv/game/feedback.sqlite3"));
}
