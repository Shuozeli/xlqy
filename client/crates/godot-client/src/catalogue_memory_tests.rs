use super::*;
use std::cell::RefCell;

/// `S2cCatalogue` frames: one item, another item, one English display name.
const OLD: &[u8] = &[
    64, 0, 0, 0, 12, 0, 0, 0, 8, 0, 12, 0, 7, 0, 8, 0, 8, 0, 0, 0, 0, 0, 0, 62, 4, 0, 0, 0, 238,
    255, 255, 255, 4, 0, 0, 0, 1, 0, 0, 0, 12, 0, 0, 0, 0, 0, 6, 0, 8, 0, 4, 0, 6, 0, 0, 0, 4, 0,
    0, 0, 1, 0, 0, 0, 97, 0, 0, 0,
];
const EMPTY: &[u8] = &[
    32, 0, 0, 0, 12, 0, 0, 0, 8, 0, 12, 0, 7, 0, 8, 0, 8, 0, 0, 0, 0, 0, 0, 62, 8, 0, 0, 0, 4, 0,
    4, 0, 4, 0, 0, 0,
];
const ENGLISH: &[u8] = &[
    92, 0, 0, 0, 12, 0, 0, 0, 8, 0, 12, 0, 7, 0, 8, 0, 8, 0, 0, 0, 0, 0, 0, 62, 20, 0, 0, 0, 16, 0,
    8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4, 0, 16, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0, 12, 0, 0, 0, 8,
    0, 12, 0, 4, 0, 8, 0, 8, 0, 0, 0, 16, 0, 0, 0, 4, 0, 0, 0, 1, 0, 0, 0, 98, 0, 0, 0, 1, 0, 0, 0,
    97, 0, 0, 0,
];

/// `OLD` with its item named `letter`: what a server with other data sends.
fn other(letter: u8) -> Vec<u8> {
    let mut frame = OLD.to_vec();
    let name = frame.len() - 4;
    frame[name] = letter;
    frame
}

/// A `CatalogueAsset` as the APK holds it: the web record without its head.
fn asset_file(locale: Locale, frame: &[u8]) -> Vec<u8> {
    asset::encode_in_band_record(locale, 0, frame)[8..].to_vec()
}

/// One phone: its APK, its files folder and what the client has installed.
struct Phone {
    memory: CatalogueMemory,
    dir: PathBuf,
    apk: Option<Vec<u8>>,
    shown: RefCell<Vec<Vec<u8>>>,
}

impl Phone {
    fn new(name: &str, apk: Option<&[u8]>) -> Self {
        let dir =
            std::env::temp_dir().join(format!("xlqy-catalogue-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self {
            memory: CatalogueMemory::default(),
            dir,
            apk: apk.map(|frame| asset_file(Locale::ZhCn, frame)),
            shown: RefCell::default(),
        }
    }

    /// The app is started again: only the files stay.
    fn restart(&mut self) {
        self.memory = CatalogueMemory::default();
        self.shown.borrow_mut().clear();
        if let Some(apk) = &self.apk {
            self.memory
                .install_built_in(Locale::ZhCn, apk, |frame| self.show(frame));
        }
    }

    fn show(&self, frame: &[u8]) {
        self.shown.borrow_mut().push(frame.to_vec());
    }

    fn path(&self, locale: Locale) -> PathBuf {
        self.dir.join(file_name(locale))
    }

    /// The hash the login names.
    fn login(&self, locale: Locale) -> u64 {
        self.memory.prepare(
            locale,
            Some(&self.path(locale)),
            || self.apk.clone(),
            |frame| self.show(frame),
        )
    }

    /// The server's answer: its catalogue, unless the login named it.
    fn answer(&self, named: u64, server: &[u8]) -> bool {
        if named == asset::content_hash(server) {
            return false;
        }
        self.show(server);
        let (locale, path) = self
            .memory
            .received(server, |locale| Some(self.path(locale)))
            .unwrap();
        self.memory
            .keep(server, locale, &path, || self.apk.clone())
            .unwrap();
        true
    }

    fn last_shown(&self) -> Vec<u8> {
        self.shown.borrow().last().cloned().unwrap()
    }
}

impl Drop for Phone {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn an_old_apk_downloads_a_new_catalogue_once() {
    // Arrange
    let mut phone = Phone::new("once", Some(OLD));
    let server = other(b'z');
    phone.restart();

    // Act: a login, a reconnect, and a login after a new start.
    let first = phone.answer(phone.login(Locale::ZhCn), &server);
    let reconnect = phone.answer(phone.login(Locale::ZhCn), &server);
    phone.restart();
    let next_start = phone.answer(phone.login(Locale::ZhCn), &server);

    // Assert
    assert_eq!((first, reconnect, next_start), (true, false, false));
    assert_eq!(phone.last_shown(), server);
}

#[test]
fn a_server_that_goes_back_is_followed_and_needs_no_record_of_the_apks_own() {
    // Arrange: the phone kept a newer catalogue than its APK has.
    let mut phone = Phone::new("back", Some(OLD));
    phone.restart();
    phone.answer(phone.login(Locale::ZhCn), &other(b'z'));
    phone.restart();

    // Act
    let sent = phone.answer(phone.login(Locale::ZhCn), OLD);
    let kept = phone.path(Locale::ZhCn).exists();
    phone.restart();
    let sent_again = phone.answer(phone.login(Locale::ZhCn), OLD);

    // Assert
    assert_eq!((sent, kept, sent_again), (true, false, false));
    assert_eq!(phone.last_shown(), OLD);
}

#[test]
fn a_damaged_record_is_deleted_and_the_apks_own_is_named() {
    let mut phone = Phone::new("damaged", Some(OLD));
    let server = other(b'z');
    let whole = asset::encode_in_band_record(Locale::ZhCn, asset::content_hash(OLD), &server);
    let mut flipped = whole.clone();
    let name = whole.len() - 8;
    flipped[name] ^= 0xff;
    let half = whole[..whole.len() / 2].to_vec();
    for broken in [flipped, half, Vec::new(), vec![0xff; 5000], b"x".to_vec()] {
        // Arrange
        std::fs::write(phone.path(Locale::ZhCn), &broken).unwrap();
        phone.restart();

        // Act
        let named = phone.login(Locale::ZhCn);

        // Assert: the login goes on with what the APK has.
        assert_eq!(named, asset::content_hash(OLD));
        assert!(!phone.path(Locale::ZhCn).exists());
        assert_eq!(*phone.shown.borrow(), [OLD.to_vec()]);
    }
}

#[test]
fn a_record_from_before_an_apk_update_is_dropped() {
    // Arrange: kept with the old APK, read with the new one.
    let mut phone = Phone::new("new-apk", Some(OLD));
    phone.restart();
    phone.answer(phone.login(Locale::ZhCn), &other(b'y'));
    let newer = other(b'z');
    phone.apk = Some(asset_file(Locale::ZhCn, &newer));
    phone.restart();

    // Act
    let named = phone.login(Locale::ZhCn);

    // Assert
    assert_eq!(named, asset::content_hash(&newer));
    assert!(!phone.path(Locale::ZhCn).exists());
}

#[test]
fn a_record_above_the_size_limit_is_neither_read_nor_written() {
    // Arrange
    let mut phone = Phone::new("large", Some(OLD));
    phone.restart();
    let file = std::fs::File::create(phone.path(Locale::ZhCn)).unwrap();
    file.set_len(MAX_RECORD + 1).unwrap();
    let mut huge = OLD.to_vec();
    huge.resize(MAX_RECORD as usize, 0);

    // Act
    let named = phone.login(Locale::ZhCn);
    let removed = !phone.path(Locale::ZhCn).exists();
    let path = phone.path(Locale::ZhCn);
    phone
        .memory
        .wanted
        .lock()
        .unwrap()
        .insert(path.clone(), asset::content_hash(&huge));
    let kept = phone.memory.keep(&huge, Locale::ZhCn, &path, || None);

    // Assert
    assert_eq!(named, asset::content_hash(OLD));
    assert!(removed);
    assert!(kept.is_ok() && !path.exists());
}

#[test]
fn each_language_has_its_own_record() {
    // Arrange: English is not in this APK file; Chinese is.
    let mut phone = Phone::new("languages", Some(OLD));
    let chinese = other(b'z');
    phone.restart();
    phone.answer(phone.login(Locale::ZhCn), &chinese);

    // Act: the player changes the language, then starts again in each.
    let at_the_switch = phone.memory.hash(Locale::En);
    phone.answer(at_the_switch, ENGLISH);
    phone.restart();
    let english = phone.login(Locale::En);
    let back = phone.login(Locale::ZhCn);

    // Assert
    assert_eq!(at_the_switch, 0);
    assert_eq!(english, asset::content_hash(ENGLISH));
    assert_eq!(back, asset::content_hash(&chinese));
    assert_eq!(phone.last_shown(), chinese);
}

#[test]
fn a_catalogue_of_another_language_is_never_named() {
    // Arrange
    let mut phone = Phone::new("other-language", None);
    phone.restart();
    phone.answer(phone.login(Locale::En), ENGLISH);

    // Act
    let chinese = phone.login(Locale::ZhCn);

    // Assert: the server sends the Chinese one.
    assert_eq!(chinese, 0);
}

#[test]
fn a_second_server_on_the_same_phone_has_its_own_record() {
    // Arrange: 单机版 with other data, then online again.
    let mut phone = Phone::new("offline", Some(OLD));
    let online = other(b'z');
    phone.restart();
    phone.answer(phone.login(Locale::ZhCn), &online);
    let offline = phone.dir.join("offline-catalogue-zh-cn.bin");

    // Act
    let named = phone.memory.prepare(
        Locale::ZhCn,
        Some(&offline),
        || phone.apk.clone(),
        |f| phone.show(f),
    );
    phone.show(OLD);
    let (locale, path) = phone
        .memory
        .received(OLD, |_| Some(offline.clone()))
        .unwrap();
    phone
        .memory
        .keep(OLD, locale, &path, || phone.apk.clone())
        .unwrap();
    let again = phone.login(Locale::ZhCn);

    // Assert: what is installed is what is named, both times.
    assert_eq!(named, asset::content_hash(&online));
    assert_eq!(again, asset::content_hash(&online));
    assert_eq!(phone.last_shown(), online);
}

#[test]
fn a_slow_writer_does_not_replace_a_newer_catalogue() {
    // Arrange: two catalogues arrive before the first is written.
    let mut phone = Phone::new("slow", Some(OLD));
    phone.restart();
    let (first, second) = (other(b'y'), other(b'z'));
    let path = phone.path(Locale::ZhCn);
    phone.memory.received(&first, |_| Some(path.clone()));
    phone.memory.received(&second, |_| Some(path.clone()));
    let apk = || phone.apk.clone();
    phone
        .memory
        .keep(&second, Locale::ZhCn, &path, apk)
        .unwrap();

    // Act
    phone.memory.keep(&first, Locale::ZhCn, &path, apk).unwrap();

    // Assert
    phone.restart();
    assert_eq!(phone.login(Locale::ZhCn), asset::content_hash(&second));
}

#[test]
fn a_killed_app_leaves_the_old_record_whole() {
    // Arrange: a record, and half of the next one beside it.
    let mut phone = Phone::new("killed", Some(OLD));
    let server = other(b'z');
    phone.restart();
    phone.answer(phone.login(Locale::ZhCn), &server);
    std::fs::write(phone.path(Locale::ZhCn).with_extension("part"), [1, 2, 3]).unwrap();

    // Act
    phone.restart();
    let named = phone.login(Locale::ZhCn);

    // Assert
    assert_eq!(named, asset::content_hash(&server));
}

#[test]
fn a_record_being_tried_when_the_app_ended_is_not_tried_again() {
    // Arrange: the app ended while it installed the record.
    let mut phone = Phone::new("tried", Some(OLD));
    phone.restart();
    phone.answer(phone.login(Locale::ZhCn), &other(b'z'));
    let path = phone.path(Locale::ZhCn);
    std::fs::rename(&path, path.with_extension("trying")).unwrap();

    // Act
    phone.restart();
    let named = phone.login(Locale::ZhCn);

    // Assert
    assert_eq!(named, asset::content_hash(OLD));
}

#[test]
fn a_folder_that_cannot_be_written_only_costs_the_next_download() {
    // Arrange: a file stands where the folder should be.
    let phone = Phone::new("no-folder", Some(OLD));
    let blocked = phone.dir.join("file");
    std::fs::write(&blocked, b"x").unwrap();
    let path = blocked.join("catalogue-zh-cn.bin");
    let server = other(b'z');
    phone.memory.received(&server, |_| Some(path.clone()));

    // Act
    let kept = phone
        .memory
        .keep(&server, Locale::ZhCn, &path, || phone.apk.clone());

    // Assert
    assert!(kept.is_err());
    assert_eq!(
        phone.memory.hash(Locale::ZhCn),
        asset::content_hash(&server)
    );
}

#[test]
fn an_empty_catalogue_frame_counts_as_chinese_and_other_frames_as_none() {
    // Arrange
    let frames: [&[u8]; 3] = [EMPTY, ENGLISH, &[1, 2, 3]];

    // Act
    let locales = frames.map(locale_of);

    // Assert
    assert_eq!(locales, [Some(Locale::ZhCn), Some(Locale::En), None]);
}
