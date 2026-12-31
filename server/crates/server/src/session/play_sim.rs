//! 玩法模拟器: the real server rules played without a client.
//!
//! A `tests/fixtures/play/*.play.json` file declares who plays, where and for
//! how long. Each run loads the whole world, plays through the ordinary
//! commands and session callbacks on a controlled clock (an hour takes about
//! fifteen seconds) and keeps the books: kills, deaths, experience, money,
//! equipment. Nothing is drawn and no socket is opened.
//!
//! `tools/play_sim.sh <name>` runs one file; see `docs/design/play-simulator.md`.
#![cfg(test)]

mod hand;
mod pet_against_players;
mod pet_watch;
mod player;
mod prey;
mod quest;
mod report;
mod tower;
mod valley;

use anyhow::{Context, Result};
use player::{Hero, Sim};
use report::Books;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Play {
    /// What the run is to answer; the report's title.
    question: String,
    /// New characters of these professions, who open their 新手大礼包.
    #[serde(default)]
    new: Vec<String>,
    /// Characters of these `<name>.world.json` files.
    #[serde(default)]
    worlds: Vec<String>,
    #[serde(default)]
    trained: Vec<player::Trained>,
    /// The pet they all bring instead of their own.
    #[serde(default)]
    pet: Option<player::Pet>,
    maps: Vec<String>,
    minutes: u64,
    /// `hand.rs` plays instead of the assistant.
    #[serde(default)]
    by_hand: bool,
    /// He goes for the world boss of the map and nothing else; the run ends
    /// with its death.
    #[serde(default)]
    boss: bool,
    /// He climbs the 通天塔 from its first floor instead; `maps` names where
    /// he comes from.
    #[serde(default)]
    tower: bool,
    /// He climbs 灵兽谷 from this floor instead.
    #[serde(default)]
    valley: u16,
    /// He does the 八仙 quest so many times instead; `maps` names where he
    /// begins.
    #[serde(default)]
    quest_rounds: u32,
    /// The dice are not seeded, so one run says little.
    runs: u32,
    #[serde(default)]
    bag: Vec<BagItem>,
    #[serde(default)]
    medicine: Option<xlqy3_shared::assistant_medicine::Config>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct BagItem {
    item: String,
    quantity: u16,
}

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/play")
}

fn load(name: &str) -> Result<Play> {
    let path = fixtures().join(format!("{name}.play.json"));
    let text = std::fs::read_to_string(&path).with_context(|| path.display().to_string())?;
    serde_json::from_str(&text).with_context(|| path.display().to_string())
}

/// One character in the tower or in 灵兽谷.
fn climb(play: &Play, hero: &Hero) -> Result<tower::Climb> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let mut sim = Sim::new(hero).await?;
        sim.get_ready(hero).await?;
        sim.bring(play.pet.as_ref()).await?;
        sim.pack(&play.bag).await?;
        let books = Books::open(&sim, hero, "").await;
        let climb = match play.valley {
            0 => sim.climb(play).await?,
            from => sim.climb_the_valley(from, play.pet.as_ref()).await?,
        };
        Ok(tower::Climb {
            hero: hero.label(),
            power: books.power,
            ..climb
        })
    })
}

/// One character on the 八仙 quest.
fn go_questing(play: &Play, hero: &Hero, map: &str) -> Result<quest::Rounds> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let mut sim = Sim::new(hero).await?;
        sim.get_ready(hero).await?;
        sim.bring(play.pet.as_ref()).await?;
        sim.pack(&play.bag).await?;
        sim.travel(map).await?;
        sim.eight_immortals(play, hero.label()).await
    })
}

/// One character on one map, from its first command to the last minute.
fn play(play: &Play, hero: &Hero, map: &str) -> Result<Books> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let mut sim = Sim::new(hero).await?;
        sim.get_ready(hero).await?;
        sim.bring(play.pet.as_ref()).await?;
        sim.pack(&play.bag).await?;
        let mut books = Books::open(&sim, hero, map).await;
        sim.travel(map).await?;
        if play.boss {
            sim.call_the_mount_bosses().await;
        }
        if play.by_hand {
            sim.by_hand = Some(hand::Hand::after(play.boss));
        } else {
            sim.fight_only(play.medicine.clone()).await?;
            sim.start_assistant().await?;
        }
        let diary = std::env::var_os("XLQY_PLAY_DIARY").is_some();
        for second in 0..play.minutes * 60 {
            let deaths = sim.one_second(map).await?;
            books.deaths += deaths;
            books.watch_idling(&sim);
            books.pet.look(&sim).await;
            if sim.hero.player.map != map {
                books.carried_away += 1;
                sim.travel(map).await?;
            }
            if play.boss && sim.prey.bosses > 0 {
                break;
            }
            if diary && (deaths > 0 || second % 60 == 59) {
                println!("{} {map} {second} {}", hero.label(), sim.diary().await);
            }
        }
        books.close(&sim).await;
        Ok(books)
    })
}

/// Every hero on every map, `runs` times, on several threads.
fn play_all<T: Send>(
    declared: &Play,
    play: impl Fn(&Play, &Hero, &str) -> Result<T> + Sync,
) -> Vec<T> {
    let heroes: Vec<Hero> = (declared.new.iter().cloned().map(Hero::New))
        .chain(declared.worlds.iter().cloned().map(Hero::World))
        .chain(declared.trained.iter().cloned().map(Hero::Trained))
        .collect();
    let mut jobs = Vec::new();
    for map in declared.maps.iter().rev() {
        for hero in heroes.iter().rev() {
            for _ in 0..declared.runs {
                jobs.push((hero, map));
            }
        }
    }
    let (jobs, done) = (Mutex::new(jobs), Mutex::new(Vec::new()));
    let threads = std::thread::available_parallelism().map_or(2, |all| (all.get() / 2).max(1));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            // A command is one large future (`game_thread::STACK_BYTES`).
            let work = || loop {
                let Some((hero, map)) = jobs.lock().unwrap().pop() else {
                    return;
                };
                let books = play(declared, hero, map)
                    .unwrap_or_else(|error| panic!("{hero:?} on {map}: {error:#}"));
                done.lock().unwrap().push(books);
            };
            std::thread::Builder::new()
                .stack_size(16 * 1024 * 1024)
                .spawn_scoped(scope, work)
                .unwrap();
        }
    });
    done.into_inner().unwrap()
}

/// The simulator itself: `XLQY_PLAY=<name>`, through `tools/play_sim.sh`.
#[test]
#[ignore = "a tool: tools/play_sim.sh"]
fn run_a_play() {
    let name = std::env::var("XLQY_PLAY").expect("XLQY_PLAY names a play file");
    let declared = load(&name).unwrap();
    // The assistant may play everywhere here, also where players may not use
    // it, to compare it with a hand.
    crate::v3_config::let_the_assistant_stand_in_for_a_hand();
    let question = &declared.question;
    let report = if declared.quest_rounds > 0 {
        let done = play_all(&declared, go_questing);
        quest::table(question, &done)
    } else if declared.tower || declared.valley > 0 {
        let done = play_all(&declared, |declared, hero, _| climb(declared, hero));
        tower::table(question, &done)
    } else {
        let done = play_all(&declared, play);
        let brought = match declared.boss {
            true => report::bosses(question, &done),
            false => report::table(question, declared.minutes, &done),
        };
        format!("{brought}\n{}", report::pets(&done))
    };
    println!("{report}");
}

#[test]
fn every_play_file_can_be_read() {
    // Arrange
    let files = std::fs::read_dir(fixtures()).unwrap();
    let names = files.filter_map(|file| {
        let name = file.ok()?.file_name().into_string().ok()?;
        name.strip_suffix(".play.json").map(str::to_string)
    });

    // Act
    let plays: Vec<Play> = names.map(|name| load(&name).unwrap()).collect();

    // Assert
    assert!(!plays.is_empty());
    for play in plays {
        assert!(play.minutes > 0 && play.runs > 0 && !play.maps.is_empty());
        assert!(play.by_hand || !play.boss, "only a hand goes for a boss");
        assert!(!play.new.is_empty() || !play.worlds.is_empty() || !play.trained.is_empty());
    }
}

#[test]
fn a_new_character_gets_ready_and_kills_monsters() {
    // Arrange
    let declared = Play {
        question: String::new(),
        new: Vec::new(),
        worlds: Vec::new(),
        trained: Vec::new(),
        pet: None,
        maps: Vec::new(),
        minutes: 3,
        by_hand: false,
        boss: false,
        tower: false,
        valley: 0,
        quest_rounds: 0,
        runs: 1,
        bag: Vec::new(),
        medicine: None,
    };
    let work = move || play(&declared, &Hero::New("道家".into()), "太湖").unwrap();

    // Act
    let thread = std::thread::Builder::new().stack_size(16 * 1024 * 1024);
    let books = thread.spawn(work).unwrap().join().unwrap();

    // Assert
    assert_eq!((books.stage, books.level), (3, 60));
    assert_eq!(
        books.worn, 10,
        "the whole starter set, the mount and the pet"
    );
    assert!(books.kills > 0);
    assert_eq!(books.numen, 0, "the easy maps of 华东 pay no 元神");
}
