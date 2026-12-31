//! Who gets a gift in a small world with a save.

use std::time::Instant;

use xlqy3_shared::models::ClientKind;

use super::*;
use crate::gift_codes::GiftCodes;
use crate::world::SharedWorld;

const FIRST: (&str, &str) = ("account-1", "甲");
const SECOND: (&str, &str) = ("account-1", "乙");
const OTHER: (&str, &str) = ("account-2", "丙");

/// The mails of holiday gifts; a login may bring others.
fn gifts(mailbox: &MailboxState) -> usize {
    let mails = mailbox.mails.iter();
    mails.filter(|mail| mail.source.starts_with(SOURCE)).count()
}

struct Game {
    folder: PathBuf,
    world: SharedWorld,
}

impl Game {
    /// On a day, with a save in which the three characters are.
    fn new(date: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("xlqy-holiday-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&folder).unwrap();
        let url = format!("sqlite:{}", folder.join("save.sqlite3").display());
        crate::db::init_schema(&url).unwrap();
        for (account, name) in [FIRST, SECOND, OTHER] {
            let player = PlayerState {
                name: name.into(),
                map: "测试地图".into(),
                level: 10,
                life: 100,
                ..PlayerState::default()
            };
            crate::db::save_player(&url, account, &player).unwrap();
        }
        let world = Self::start(&url, date);
        Self { folder, world }
    }

    fn start(url: &str, date: &str) -> SharedWorld {
        let mut world = World::new(
            Default::default(),
            Default::default(),
            crate::passability::PassabilityMap::new(),
            Default::default(),
        );
        world.data_mut().items = ItemCatalogue::load(&data()).unwrap();
        world.set_simulation_clock(engine_clock::controlled_clock_at(noon(date)));
        world.holiday_gifts = HolidayGifts::load(&data(), items()).unwrap();
        let rules = crate::gift_codes::GiftRules::load(&data(), items()).unwrap();
        world.gift_codes = GiftCodes::new(rules, crate::db::gift_codes::load(url).unwrap());
        let world = crate::world::share(world);
        world.save_to(url);
        world
    }

    fn url(&self) -> String {
        format!("sqlite:{}", self.folder.join("save.sqlite3").display())
    }

    /// The same save, after a restart on `date`.
    async fn restart(&mut self, date: &str) {
        self.world.saves_written().await.unwrap();
        self.world = Self::start(&self.url(), date);
    }

    /// Come in as [`crate::ws`] does.
    async fn login(&self, (account, name): (&str, &str)) {
        let read = crate::db::load_player_record(&self.url(), account, name);
        let read = read.unwrap().unwrap();
        let link = crate::session::admit_character_session(
            &self.world,
            &self.url(),
            account,
            read.player,
            read.revision,
            Instant::now(),
            ClientKind::Desktop,
        )
        .await
        .unwrap();
        let mut world = self.world.open();
        world.storage_revisions.insert(name.into(), link.revision);
    }

    fn tick(&self) {
        super::super::tick(&mut self.world.open());
    }

    fn mails(&self, name: &str) -> usize {
        gifts(&self.world.open().online[name].mailbox)
    }

    async fn stored_mails(&self, (account, name): (&str, &str)) -> usize {
        self.world.saves_written().await.unwrap();
        let read = crate::db::load_player_record(&self.url(), account, name);
        gifts(&read.unwrap().unwrap().player.mailbox)
    }

    async fn stored_notes(&self) -> Vec<(String, String)> {
        self.world.saves_written().await.unwrap();
        let save = rusqlite::Connection::open(self.folder.join("save.sqlite3")).unwrap();
        let mut rows = save
            .prepare("SELECT batch, redeemed_by FROM gift_codes ORDER BY redeemed_by")
            .unwrap();
        let rows = rows.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        rows.unwrap().map(Result::unwrap).collect()
    }
}

impl Drop for Game {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

fn note(account: &str) -> (String, String) {
    ("new_year_2027".into(), account.into())
}

#[tokio::test]
async fn everybody_who_plays_gets_it_once() {
    // Arrange
    let game = Game::new("2027-01-01");
    game.login(FIRST).await;
    game.login(OTHER).await;

    // Act
    game.tick();
    game.tick();

    // Assert
    assert_eq!([FIRST, OTHER].map(|(_, name)| game.mails(name)), [1, 1]);
    assert_eq!(game.stored_mails(FIRST).await, 1);
    assert_eq!(game.stored_mails(OTHER).await, 1);
    let notes = [note("account-1"), note("account-2")];
    assert_eq!(game.stored_notes().await, notes);
}

#[tokio::test]
async fn it_comes_only_on_its_days() {
    for (date, mails) in [("2026-12-31", 0), ("2027-01-03", 1), ("2027-01-04", 0)] {
        // Arrange
        let game = Game::new(date);
        game.login(FIRST).await;

        // Act
        game.tick();

        // Assert
        assert_eq!(game.mails(FIRST.1), mails, "{date}");
    }
}

#[tokio::test]
async fn an_account_gets_it_once_across_characters_and_restarts() {
    // Arrange
    let mut game = Game::new("2027-01-01");
    game.login(FIRST).await;
    game.tick();

    // Act
    game.restart("2027-01-02").await;
    game.login(SECOND).await;
    game.tick();

    // Assert
    assert_eq!(game.mails(SECOND.1), 0);
    assert_eq!(game.stored_mails(FIRST).await, 1);
    assert_eq!(game.stored_notes().await, [note("account-1")]);
}

#[tokio::test]
async fn somebody_still_on_the_way_in_gets_it_later() {
    // Arrange
    let game = Game::new("2027-01-01");
    game.login(FIRST).await;
    let revision = game.world.open().storage_revisions.remove(FIRST.1).unwrap();

    // Act
    game.tick();
    let too_early = game.mails(FIRST.1);
    game.world
        .open()
        .storage_revisions
        .insert(FIRST.1.into(), revision);
    game.tick();

    // Assert
    assert_eq!((too_early, game.mails(FIRST.1)), (0, 1));
}

#[tokio::test]
async fn a_full_mailbox_gets_it_once_there_is_room() {
    // Arrange
    let game = Game::new("2027-01-01");
    game.login(FIRST).await;
    let change = |change: &dyn Fn(&mut MailboxState)| {
        change(&mut game.world.open().online.get_mut(FIRST.1).unwrap().mailbox);
    };
    change(&|mailbox| {
        let mail = mailed("2027-01-01").mailbox.mails.remove(0);
        mailbox.mails = vec![mail; MAX_MAILS];
    });

    // Act
    game.tick();
    let full = game.mails(FIRST.1);
    change(&|mailbox| mailbox.mails.truncate(1));
    game.tick();

    // Assert
    assert_eq!((full, game.mails(FIRST.1)), (MAX_MAILS, 2));
}

/// The save may be written, or not, but never the one without the other.
#[tokio::test]
async fn the_mail_and_the_note_are_saved_together() {
    // Arrange: the note cannot be written.
    let game = Game::new("2027-01-01");
    game.login(FIRST).await;
    let save = rusqlite::Connection::open(game.folder.join("save.sqlite3")).unwrap();
    save.execute_batch(
        "CREATE TRIGGER no_note BEFORE INSERT ON gift_codes
         BEGIN SELECT RAISE(ABORT, 'no'); END;",
    )
    .unwrap();

    // Act
    game.tick();
    let written = tokio::time::timeout(
        std::time::Duration::from_secs(2),
        game.world.saves_written(),
    )
    .await;

    // Assert
    assert!(!matches!(written, Ok(Ok(()))));
    let stored = crate::db::load_player_record(&game.url(), FIRST.0, FIRST.1);
    assert!(stored.unwrap().unwrap().player.mailbox.mails.is_empty());
}
