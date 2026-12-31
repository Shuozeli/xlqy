//! Every name, map and `[x,y]` of every quest text: is it a link, does the
//! link lead to somebody who stands there, and does the walk arrive?
//!
//! The walk is the client's own trip over the real obstacle grids and portals,
//! only without the clock. `tools/quest_text/audit_links.py` prints the
//! numbers of the same run.

#[path = "quest_links/ground.rs"]
mod ground;
#[path = "quest_links/mentions.rs"]
mod mentions;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use ground::{Ground, Outcome};
use mentions::{chapter_map, read_json, tasks, Step, Task};
use xlqy_core::wayfinding::links::{cell_of, CELL_TOLERANCE};
use xlqy_core::wayfinding::places::{self, Here};
use xlqy_core::wayfinding::{Destination, LinkKind, LinkTarget, TextRun};

/// `text<TAB>reason` of coloured words that lead nowhere on purpose.
const UNLINKED: &str = include_str!("quest_links/unlinked.tsv");
/// `map<TAB>reason`: maps no portal and no boatman leads to.
const NO_WAY: &str = include_str!("quest_links/no_way.tsv");

fn rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| line.split('\t').collect())
}

fn runs(step: &Step) -> Vec<TextRun> {
    let quest = step.text();
    quest.requirement_lines().into_iter().chain(quest.description_lines()).flatten().collect()
}

/// Coloured words as the player sees them, with the link under them if any.
fn coloured(step: &Step) -> Vec<(String, Vec<LinkTarget>)> {
    let mut found: Vec<(String, Vec<LinkTarget>, Option<[u8; 3]>)> = Vec::new();
    let mut last = None;
    for run in runs(step) {
        if run.color.is_some() {
            match found.last_mut().filter(|_| last == run.color) {
                Some((text, links, _)) => {
                    text.push_str(&run.text);
                    links.extend(run.link.clone());
                }
                None => found.push((run.text.clone(), run.link.iter().cloned().collect(), run.color)),
            }
        }
        last = run.color;
    }
    found.into_iter().map(|(text, links, _)| (text, links)).collect()
}

fn start(task: &Task) -> (&'static str, (f32, f32)) {
    match chapter_map(task) {
        "江陵府" => ("江陵府", (14_000.0, 12_000.0)),
        _ => ("杭州城", (8_300.0, 7_700.0)),
    }
}

#[derive(Default)]
struct Count {
    total: usize,
    linked: usize,
    linked_before: usize,
}

#[test]
fn every_coloured_name_of_a_quest_is_a_link_or_a_known_exception() {
    // Arrange
    let known: HashMap<&str, &str> = rows(UNLINKED).map(|row| (row[0], row[1])).collect();
    let mut used = BTreeSet::new();
    let mut counts: BTreeMap<(bool, &str), Count> = BTreeMap::new();
    let mut lost: BTreeMap<String, Vec<String>> = BTreeMap::new();

    // Act
    for task in tasks() {
        for step in &task.steps {
            for (text, links) in coloured(step) {
                let kind = match links.first().map(|link| link.kind) {
                    Some(LinkKind::Person) => "person",
                    Some(LinkKind::Monster) => "monster",
                    Some(LinkKind::Map) => "map",
                    Some(LinkKind::Cell) => "cell",
                    None if step.items.iter().any(|item| text.contains(item.as_str())) => continue,
                    None => match known.get(text.as_str()) {
                        Some(reason) => {
                            used.insert(text.clone());
                            match *reason {
                                "event" => "event person",
                                "unfinished" => "person the game never got",
                                _ => continue,
                            }
                        }
                        None => {
                            lost.entry(text).or_default().push(format!("{} {}", task.id, step.index));
                            continue;
                        }
                    },
                };
                let count = counts.entry((!task.main, kind)).or_default();
                count.total += 1;
                count.linked += usize::from(!links.is_empty());
            }
        }
    }

    // Assert
    for ((side, kind), count) in &counts {
        println!(
            "{} {kind}: {} coloured, {} linked",
            if *side { "other quests" } else { "main quests" },
            count.total,
            count.linked
        );
    }
    for (text, at) in &lost {
        println!("NO LINK\t{text}\t{}", at.join(", "));
    }
    let stale: Vec<_> = known.keys().filter(|text| !used.contains(**text)).collect();
    assert!(lost.is_empty(), "{} coloured words lead nowhere", lost.len());
    assert!(stale.is_empty(), "unlinked.tsv rows no quest needs any more: {stale:?}");
}

/// Every link of the texts and every one of the step's people.
fn all_links(task: &Task, step: &Step) -> Vec<(String, LinkTarget)> {
    let mut found: Vec<(String, LinkTarget)> =
        runs(step).into_iter().filter_map(|run| Some((run.text, run.link?))).collect();
    for (name, link) in step.text().named() {
        found.extend(link.map(|link| (name.to_owned(), link)));
    }
    let _ = task;
    found
}

#[test]
fn a_cell_beside_a_name_is_where_that_person_stands() {
    // Arrange
    let mut by_distance: BTreeMap<i32, usize> = BTreeMap::new();
    let mut wrong = Vec::new();

    // Act
    for task in tasks() {
        for step in &task.steps {
            for (text, link) in all_links(&task, step) {
                let Some(cell) = link.cell.filter(|_| link.kind == LinkKind::Person) else {
                    continue;
                };
                let off = link
                    .places()
                    .into_iter()
                    .filter_map(|place| place.point.map(cell_of))
                    .map(|(x, y)| (x - cell.0).abs().max((y - cell.1).abs()))
                    .min()
                    .unwrap_or(i32::MAX);
                *by_distance.entry(off).or_default() += 1;
                if off > CELL_TOLERANCE {
                    wrong.push(format!("{} {}: {text} is off by {off}", task.id, step.index));
                }
            }
        }
    }

    // Assert
    println!("cells beside a person, by distance: {by_distance:?}");
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn the_cells_the_dialogues_tell_are_where_their_people_stand() {
    let (total, wrong) = mentions::dialogue_cells();
    println!("cells in dialogues: {total}, {} wrong", wrong.len());
    assert!(total > 0);
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn every_link_of_every_quest_is_walked_to_its_end() {
    // Arrange
    let ground = Ground::load();
    let known: BTreeSet<&str> = rows(NO_WAY).map(|row| row[0]).collect();
    let mut used = BTreeSet::new();
    let mut walked: HashMap<(String, LinkTarget), Outcome> = HashMap::new();
    let mut counts: BTreeMap<(bool, &str), usize> = BTreeMap::new();
    let mut steps_with_way = [0usize; 2];
    let mut lost = Vec::new();

    // Act
    for task in tasks() {
        let (map, pos) = start(&task);
        for step in &task.steps {
            let links = all_links(&task, step);
            steps_with_way[usize::from(!task.main)] += usize::from(!links.is_empty());
            for (text, link) in links {
                let outcome = walked
                    .entry((map.to_owned(), link.clone()))
                    .or_insert_with(|| ground.walk(&link, Here { map, pos }))
                    .clone();
                let kind = match &outcome {
                    Outcome::Arrived { hops: 0 } => "arrived on the same map",
                    Outcome::Arrived { .. } => "arrived on another map",
                    Outcome::Ferry(_) => "led to the ferry",
                    Outcome::Said(_) => "told in words",
                    Outcome::NoWay(map) if known.contains(map.as_str()) => {
                        used.insert(map.clone());
                        "told in words that no way leads there"
                    }
                    Outcome::NoWay(_) => "lost",
                    Outcome::Lost(_) => "lost",
                };
                if kind == "lost" {
                    lost.push(format!("{}\t{text}\t{} {}", task.id, step.index, outcome.told()));
                }
                *counts.entry((!task.main, kind)).or_default() += 1;
            }
        }
    }

    // Assert
    println!("main quest steps with a link: {}, others: {}", steps_with_way[0], steps_with_way[1]);
    for ((side, kind), count) in &counts {
        println!("{} {kind}: {count}", if *side { "other quests" } else { "main quests" });
    }
    lost.sort();
    lost.dedup();
    for row in &lost {
        println!("LOST\t{row}");
    }
    let stale: Vec<_> = known.iter().filter(|map| !used.contains(**map)).collect();
    assert!(lost.is_empty(), "{} links do not arrive", lost.len());
    assert!(stale.is_empty(), "no_way.tsv rows no quest needs any more: {stale:?}");
}

#[test]
fn a_new_character_gets_from_the_storyteller_to_his_friend_without_a_mount() {
    // Arrange: where 尺素仙笺 sets everybody down, behind a low fence.
    let mut ground = Ground::load();
    ground.mounts = false;
    let prologue = tasks().into_iter().find(|task| task.id == "序言").expect("the prologue");
    let (_, friend) = all_links(&prologue, &prologue.steps[0]).remove(0);

    // Act
    let end = ground.walk(&friend, Here { map: "杭州城", pos: (20_850.0, 8_999.0) });

    // Assert
    assert_eq!(friend.name, "韩闯");
    assert!(matches!(end, Outcome::Arrived { hops: 0 }), "{end:?}");
}

#[test]
fn the_numbers_before_the_links_in_the_text() {
    // The old rule: only the names a script lists for the step were links, and
    // only on the map the character stands on.
    let presentation = read_json("tasks/task_presentation.json");
    let stands = |name: &str, map: &str| {
        presentation["maps"].as_array().unwrap().iter().any(|row| {
            row["name"] == map
                && row["placements"].as_array().unwrap().iter().any(|at| at["name"] == name)
        })
    };
    let mut before = [Count::default(), Count::default()];
    let (mut steps, mut dead) = ([0usize; 2], [0usize; 2]);
    for task in tasks() {
        let side = usize::from(!task.main);
        for step in &task.steps {
            let home = start(&task).0;
            let links = all_links(&task, step);
            let mut any = false;
            for (_, link) in &links {
                before[side].total += 1;
                before[side].linked += 1;
                let map = link.map.as_deref().unwrap_or(home);
                if step.npc_names.contains(&link.name) && stands(&link.name, map) {
                    before[side].linked_before += 1;
                    any = true;
                }
            }
            steps[side] += usize::from(!links.is_empty());
            dead[side] += usize::from(!links.is_empty() && !any);
        }
    }
    for (side, name) in ["main quests", "other quests"].into_iter().enumerate() {
        println!(
            "{name}: {} mentions of a place; {} of them named in the old link lines; \
             {} of {} steps had no working link at all",
            before[side].total, before[side].linked_before, dead[side], steps[side]
        );
    }
    assert!(before[0].linked > before[0].linked_before);
}

#[test]
fn the_text_of_the_old_catalogue_names_is_unchanged() {
    // A click must never eat a character: the runs of a text are its text.
    for task in tasks() {
        for step in &task.steps {
            let shown: String = runs(step).into_iter().map(|run| run.text).collect();
            let plain: String = [&step.requirement, &step.description]
                .into_iter()
                .map(|text| mentions::strip(text))
                .collect();
            assert_eq!(shown, plain, "{} {}", task.id, step.index);
        }
    }
}

#[test]
fn people_with_namesakes_go_to_the_map_the_quest_means() {
    for (quest, name, map) in [
        ("序言", "韩闯", "杭州城"),
        ("仙侣起程", "韩闯", "杭州城"),
        ("他乡故知", "韩闯", "江陵府"),
        ("魔海螳螂", "韩闯", "江陵府"),
        ("一拍两散", "赤魔侯", "巫山秘道"),
        ("清理门户", "赤魔侯", "江陵府"),
        ("爱财如命", "城门守卫", "江陵府"),
        ("杭州画舫", "小青", "杭州城"),
    ] {
        // Arrange
        let task = tasks().into_iter().find(|task| task.id == quest).expect(quest);
        let link = task
            .steps
            .iter()
            .flat_map(|step| all_links(&task, step))
            .map(|(_, link)| link)
            .find(|link| link.name == name)
            .unwrap_or_else(|| panic!("{quest} has no link to {name}"));

        // Act: from either city.
        let went = ["杭州城", "江陵府"].map(|here| {
            match link.destination(Here { map: here, pos: (9_000.0, 9_000.0) }, None) {
                Destination::Walk { map, .. } => map,
                Destination::Say(why) => why,
            }
        });

        // Assert
        assert_eq!(went, [map, map], "{quest}");
    }
    assert!(places::npc_places("韩闯").len() > 1);
}
