use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::MutexGuard;

use serde_json::Value;

use super::*;
use crate::ui::WorldSnapshot;
use budget::Budget;
use disk::Mark;
use scrub::Known;
use worker::Worker;

/// The switch and the kept lines belong to the whole program.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

fn alone(on: bool) -> MutexGuard<'static, ()> {
    let guard = ONE_AT_A_TIME.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    ENABLED.store(on, Ordering::Release);
    CRUMB_LOG.lock().unwrap().clear();
    guard
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("xlqy-reports-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

fn config() -> Config {
    Config::parse("https://abc123@errors.example.com/7", "dev").unwrap()
}

fn phone() -> Phone {
    Phone {
        release: "xlqy@9.9.9+test".into(),
        logic: 61,
        system: "Android".into(),
        system_version: "16".into(),
        model: "Test Phone".into(),
        started: std::time::Instant::now(),
    }
}

fn note_of(text: &str) -> Crumb {
    Crumb { at: 1.0, topic: Topic::Connection.name(), text: text.into() }
}

type Sent = Rc<RefCell<Vec<String>>>;

/// A thread's worth of work without the thread; `answers`: is there a connection?
fn worker(dir: &Path, answers: bool) -> (Worker<impl FnMut(&str, &str) -> bool>, Sent) {
    let sent = Sent::default();
    let seen = Rc::clone(&sent);
    let post = move |_: &str, body: &str| {
        seen.borrow_mut().push(body.to_owned());
        answers
    };
    (Worker::new(config(), phone(), Disk::new(dir.into()), post), sent)
}

fn event_of(body: &str) -> Value {
    serde_json::from_str(body.lines().nth(2).unwrap()).unwrap()
}

/// A world full of names, and people talking in it.
fn crowded_world() -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "云中客".into();
    world.team.leader = "队长甲".into();
    world.trade.partner = "商人乙".into();
    world.friends.push(crate::ui::FriendRow { name: "好友丙".into(), ..Default::default() });
    let entity = |name: &str, kind: &str| crate::ui::Entity {
        name: name.into(),
        kind: kind.into(),
        ..Default::default()
    };
    world.entities = vec![entity("路人丁", "player"), entity("花蝴蝶", "monster")];
    let said = crate::ui::ChatLine {
        from: "话多的戊".into(),
        text: "今晚八点老地方见".into(),
        ..Default::default()
    };
    world.chat_log = std::sync::Arc::new(vec![said]);
    world
}

#[test]
fn names_chat_and_passwords_planted_in_the_words_do_not_come_out() {
    // Arrange
    let _alone = alone(true);
    let known = Known::of(&crowded_world());
    crate::client_log::hide("geheim-9Q");
    let words = [
        "login account=wanderer77 password: \"opensesame\" ok",
        "{\"token\":\"tok-55aa\",\"char\":\"someone\"}",
        "resume with geheim-9Q",
        "closed: wss://game.example.com/ws?account=wanderer77",
        "connect 203.0.113.9:7443 refused",
        "texture of 路人丁 and 队长甲 missing",
        "trade with 商人乙, friend 好友丙, me 云中客",
        "drew 今晚八点老地方见 at 3,4",
        "a stranger 从没见过的人 in the way",
        "Invalid access to property or key 'Zhang San' on a base object of type 'Dictionary'",
        "byte index 1 is not a char boundary; it is inside `Li Si`",
        "cannot open /home/somebody/x.rs, /Users/janedoe/y or /storage/emulated/0/list.txt",
        "it doesn't end \"Wang Wu",
    ];
    // Act
    let texts = words.map(|words| scrub::error_text(words, &known)).join("\n");
    // Assert
    for private in [
        "wanderer77", "opensesame", "tok-55aa", "someone", "geheim-9Q", "game.example.com", "203.0.113.9",
        "路人丁", "队长甲", "商人乙", "好友丙", "云中客", "今晚八点", "从没见过", "Zhang San", "Li Si", "Wang Wu",
        "somebody", "janedoe", "list.txt",
    ] {
        assert!(!texts.contains(private), "{private} in {texts}");
    }
    assert!(texts.contains("Invalid access to property or key … on a base object of type Dictionary"), "{texts}");
    assert!(texts.contains("it doesn't end …"), "{texts}");
}

#[test]
fn a_note_and_an_error_lose_the_names_before_they_are_kept() {
    // Arrange
    let _alone = alone(true);
    let (mut worker, sent) = worker(&folder("notes"), true);
    // Act
    worker.take(Job::Note(note_of("closed: 从没见过的人 \"left\"")));
    worker.take(Job::Report(Report::new("engine", "res://a.gd:3 f: no key 'Zhang San'".into())));
    // Assert
    let event = event_of(&sent.borrow()[0]);
    assert_eq!(event["breadcrumbs"]["values"][0]["message"], "closed: … …");
    assert_eq!(event["breadcrumbs"]["values"][0]["category"], "connection");
    assert_eq!(event["message"]["formatted"], "res://a.gd:3 f: no key …");
}

#[test]
fn a_report_names_the_version_the_phone_and_the_last_notes() {
    // Arrange
    let _alone = alone(true);
    let crumbs = vec![note_of("open")];
    let report = Report::new("engine", "no such file".into());
    // Act
    let disk = Disk::new(folder("content"));
    let body = event::build(&report, &phone(), &config(), crumbs, &Known::default(), &disk);
    // Assert
    let event = event_of(&body);
    assert_eq!(event["release"], "xlqy@9.9.9+test");
    assert_eq!(event["environment"], "dev");
    assert_eq!(event["tags"]["logic"], "61");
    assert_eq!(event["contexts"]["device"]["model"], "Test Phone");
    assert_eq!(event["contexts"]["os"]["version"], "16");
    assert_eq!(event["message"]["formatted"], "no such file");
    assert_eq!(event["breadcrumbs"]["values"][0]["message"], "open");
    assert_eq!(event["user"].as_object().unwrap().len(), 1, "only the random number");
    assert_eq!(event["tags"].as_object().unwrap().len(), 3, "nothing about who plays");
}

#[test]
fn a_report_has_a_largest_size_and_keeps_the_newest_notes() {
    // Arrange
    let _alone = alone(true);
    let crumbs = (0..100).map(|n| note_of(&format!("{n} {}", "x".repeat(999)))).collect();
    let report = Report::new("engine", "x".repeat(100_000));
    // Act
    let disk = Disk::new(folder("size"));
    let body = event::build(&report, &phone(), &config(), crumbs, &Known::default(), &disk);
    // Assert
    assert!(body.len() <= 64 * 1024, "{}", body.len());
    let event = event_of(&body);
    let kept = event["breadcrumbs"]["values"].as_array().unwrap();
    assert!(kept.last().unwrap()["message"].as_str().unwrap().starts_with("99 "));
}

#[test]
fn switched_off_sends_nothing_and_keeps_nothing() {
    // Arrange
    let _alone = alone(false);
    let dir = folder("off");
    let disk = Disk::new(dir.clone());
    disk.keep("an old report");
    disk.write_panic("a panic");
    let (mut worker, sent) = worker(&dir, true);
    // Act
    worker.begin();
    worker.take(Job::Report(Report::new("engine", "an error".into())));
    // Assert
    assert!(sent.borrow().is_empty());
    assert!(disk.take_waiting().is_empty());
    assert!(!disk.has_panic());
}

#[test]
fn switching_off_deletes_what_was_waiting() {
    // Arrange
    let _alone = alone(true);
    let dir = folder("switch");
    let (mut worker, _) = worker(&dir, false);
    worker.take(Job::Note(note_of("open")));
    worker.take(Job::Report(Report::new("engine", "an error".into())));
    // Act
    ENABLED.store(false, Ordering::Release);
    worker.take(Job::Switched);
    // Assert
    assert!(Disk::new(dir).take_waiting().is_empty());
    assert!(CRUMB_LOG.lock().unwrap().is_empty());
}

#[test]
fn without_a_connection_a_report_gets_one_more_chance() {
    // Arrange
    let _alone = alone(true);
    let dir = folder("offline");
    let (mut first, _) = worker(&dir, false);
    first.take(Job::Report(Report::new("engine", "an error".into())));
    // Act
    let tries = [(); 2].map(|()| {
        let (mut next, sent) = worker(&dir, false);
        next.begin();
        let tried = sent.borrow().len();
        tried
    });
    // Assert
    assert_eq!(tries, [1, 0]);
}

#[test]
fn without_a_connection_only_a_few_reports_wait() {
    // Arrange
    let _alone = alone(true);
    let dir = folder("few");
    let (mut worker, sent) = worker(&dir, false);
    // Act
    for word in ["a", "b", "c", "d", "e", "f", "g", "h"] {
        worker.take(Job::Report(Report::new("engine", word.into())));
    }
    // Assert
    assert_eq!(sent.borrow().len(), 1, "one try shows that there is no connection");
    assert_eq!(Disk::new(dir).take_waiting().len(), 5);
}

#[test]
fn an_error_that_comes_back_every_frame_is_one_report() {
    // Arrange
    let _alone = alone(true);
    let (mut worker, sent) = worker(&folder("loop"), true);
    // Act
    for frame in 0..1_000 {
        let message = format!("frame {frame}: no picture");
        worker.take(Job::Report(Report::new("engine", message)));
    }
    // Assert
    assert_eq!(sent.borrow().len(), 1);
}

#[test]
fn an_app_that_fails_at_every_start_stops_reporting_for_the_day() {
    // Arrange
    let mut saved = String::new();
    // Act: ten starts today, one tomorrow.
    let answers: Vec<bool> = (0..11)
        .map(|start| {
            let mut budget = Budget::new(&saved);
            let ok = budget.take("panic", "broken", if start < 10 { 100 } else { 101 });
            saved = budget.save();
            ok
        })
        .collect();
    // Assert
    assert_eq!(answers.iter().filter(|ok| **ok).count(), 4);
    assert!(answers[10]);
}

#[test]
fn one_run_and_one_day_have_a_largest_number() {
    // Arrange
    let words: Vec<String> = (0..60u8).map(|n| char::from(b'A' + n % 26).to_string().repeat(1 + n as usize)).collect();
    let mut run = Budget::new("");
    // Act
    let first = words[..40].iter().filter(|word| run.take("engine", word, 5)).count();
    let mut next = Budget::new(&run.save());
    let second = words[40..].iter().filter(|word| next.take("engine", word, 5)).count();
    // Assert
    assert_eq!((first, second), (5, 5));
}

#[test]
fn a_panic_of_the_last_run_is_sent_once() {
    // Arrange
    let _alone = alone(true);
    let dir = folder("panic");
    let report = Report::new("panic", "panicked at src/x.rs:1:2:\nbroken".into());
    let disk = Disk::new(dir.clone());
    disk.write_panic(&event::build(&report, &phone(), &config(), Vec::new(), &Known::default(), &disk));
    // Act
    let sent = [(); 2].map(|()| {
        let (mut worker, sent) = worker(&dir, true);
        worker.begin();
        let sent = sent.borrow();
        sent.iter().map(|body| event_of(body)["tags"]["kind"].clone()).collect::<Vec<_>>()
    });
    // Assert
    assert_eq!(sent, [vec![Value::from("panic")], Vec::new()]);
}

#[test]
fn the_mark_stays_only_when_the_game_ends_on_the_screen() {
    // Arrange
    let _alone = alone(true);
    let left = |name: &str, end: &dyn Fn(&Disk)| {
        let dir = folder(name);
        let (mut worker, _) = worker(&dir, true);
        let disk = worker.disk_for_test();
        disk.set_front(true);
        worker.take(Job::Mark);
        end(&disk);
        // What was still in the queue comes too late to matter.
        worker.take(Job::Mark);
        Disk::new(dir).take_mark().is_some()
    };
    // Act
    let cut = left("cut", &|_| {});
    let gone_to_the_back = left("back", &|disk| disk.set_front(false));
    // Assert
    assert!(cut);
    assert!(!gone_to_the_back);
}

#[test]
fn android_tells_why_the_run_was_cut() {
    // Arrange
    let mark = Mark { started: 1_000, release: "xlqy@9.9.8+old".into(), logic: 60 };
    let told = |reason, ended_at| {
        exit::report(&mark, &exit::Told { reason, ended_at, memory_kb: 2_048 })
    };
    // Act
    let memory = told(3, 1_600).unwrap();
    let crash = told(5, 1_600).unwrap();
    let unknown = told(0, 0).unwrap();
    let older_run = told(3, 400).unwrap();
    // Assert
    assert_eq!((memory.kind, crash.kind, unknown.kind, older_run.kind), ("memory", "crash", "cut", "cut"));
    assert_eq!(memory.release, Some(("xlqy@9.9.8+old".into(), 60)));
    assert_eq!(memory.extra[0], ("minutes_until_the_end", 10));
    for by_the_player in [1, 8, 10, 11, 15, 16] {
        assert!(told(by_the_player, 1_600).is_none(), "{by_the_player}");
    }
}

#[test]
fn the_receiver_is_read_from_its_address() {
    // Arrange
    let broken = ["", "https://errors.example.com/7", "ftp://abc@errors.example.com/7", "https://abc@errors.example.com/x"];
    // Act
    let url = config().url;
    // Assert
    assert_eq!(url, "https://errors.example.com/api/7/envelope/?sentry_version=7&sentry_key=abc123");
    for dsn in broken {
        assert_eq!(Config::parse(dsn, "dev"), None, "{dsn}");
    }
}

#[test]
fn this_installation_keeps_its_random_number() {
    // Arrange
    let disk = Disk::new(folder("device"));
    // Act
    let numbers = [disk.device(), disk.device(), Disk::new(folder("device-2")).device()];
    // Assert
    assert_eq!(numbers[0], numbers[1]);
    assert_ne!(numbers[0], numbers[2]);
}
