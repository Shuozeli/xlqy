use super::{newcomer_tip, tracked_quests};
use crate::wayfinding::LinkKind;
use crate::world::{AscensionClass, Quest, QuestObj, WorldSnapshot};

fn quest(id: &str, npc: &str, text: &str, goals: &[(&str, i64, i64)]) -> Quest {
    Quest {
        id: id.into(),
        title: id.into(),
        status: "进行中".into(),
        npc: npc.into(),
        text: text.into(),
        objectives: goals
            .iter()
            .map(|&(target, progress, required)| QuestObj {
                target: target.into(),
                progress,
                required,
                complete: progress >= required,
                ..QuestObj::default()
            })
            .collect(),
        ..Quest::default()
    }
}

fn world(level: i64, quests: Vec<Quest>) -> WorldSnapshot {
    let mut world = WorldSnapshot { quests, ..WorldSnapshot::default() };
    world.char.map = "杭州城".into();
    world.char.level = level;
    world
}

#[test]
fn an_accepted_quest_says_what_to_do_and_leads_there() {
    // Arrange
    let world = world(
        2,
        vec![
            quest("途中", "严老汉", "帮助严老汉", &[("花蝴蝶", 3, 20)]),
            quest("杀完", "严老汉", "帮助严老汉", &[("花蝴蝶", 20, 20)]),
            quest("找人", "欧冶子", "去找欧冶子", &[]),
        ],
    );

    // Act
    let rows = tracked_quests(&world);

    // Assert: the latest first.
    let told: Vec<_> = rows
        .iter()
        .map(|row| {
            let link = row.link.as_ref().expect("a place");
            (row.title.as_str(), row.goal.as_str(), row.ready, link.name.as_str(), link.kind)
        })
        .collect();
    assert_eq!(
        told,
        [
            ("找人", "去找欧冶子", false, "欧冶子", LinkKind::Person),
            ("杀完", "去找严老汉", true, "严老汉", LinkKind::Person),
            ("途中", "花蝴蝶 3/20", false, "花蝴蝶", LinkKind::Monster),
        ]
    );
}

#[test]
fn prologues_activities_and_finished_quests_are_left_out() {
    // Arrange
    let mut activity = quest("activity:daily/tower", "", "", &[("通天塔", 0, 1)]);
    activity.activity = true;
    let mut finished = quest("旧事", "严老汉", "", &[]);
    finished.status = "已完成".into();
    let mut prologue = quest("序言", "", "", &[]);
    prologue.description = "初到杭州，巧遇故人<color=10,250,200>韩闯[30,143]</color>!".into();

    // Act
    let rows = tracked_quests(&world(30, vec![activity, finished, prologue]));

    // Assert
    assert_eq!(rows, []);
}

#[test]
fn a_step_that_only_has_words_shows_them_without_their_marks() {
    // Arrange
    let step = quest("一拍两散", "", "到<color=10,250,200>巫山秘道</color>找到赤魔侯.", &[]);

    // Act
    let rows = tracked_quests(&world(60, vec![step]));

    // Assert
    assert_eq!(rows[0].goal, "到巫山秘道找到赤魔侯.");
    assert!(rows[0].link.is_some());
}

#[test]
fn a_newcomer_without_a_quest_is_sent_to_the_first_one() {
    // Arrange: the prologue leaves nothing to do.
    let world = world(1, vec![quest("序言", "", "", &[])]);

    // Act
    let tip = newcomer_tip(&world).expect("a tip");

    // Assert
    assert_eq!((tip.title.as_str(), tip.goal.as_str()), ("消灭害虫", "去找严老汉"));
    let link = tip.link.expect("a place");
    assert_eq!((link.name.as_str(), link.map.as_deref()), ("严老汉", Some("杭州城")));
    assert!(!link.places().is_empty());
}

#[test]
fn nobody_else_is_sent_there() {
    // Arrange
    let mut done = quest("【启缘篇】消灭害虫", "严老汉", "", &[]);
    done.status = "已完成".into();
    let mut reborn = world(5, Vec::new());
    reborn.char.asc_class = AscensionClass::First;
    let worlds = [
        ("not in the game yet", world(0, Vec::new())),
        ("no newcomer", world(20, Vec::new())),
        ("reborn", reborn),
        ("did it", world(9, vec![done])),
        ("has another quest", world(3, vec![quest("找人", "欧冶子", "", &[])])),
    ];

    // Act
    let sent: Vec<&str> = worlds
        .iter()
        .filter(|(_, world)| newcomer_tip(world).is_some())
        .map(|(who, _)| *who)
        .collect();

    // Assert
    assert_eq!(sent, Vec::<&str>::new());
}
