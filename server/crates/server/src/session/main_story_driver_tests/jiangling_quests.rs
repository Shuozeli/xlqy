//! The quests of 江陵府 and 武陵源 whose scripts have a doubled bracket,
//! `GetItem(("name",1,...)`: each begins, goes on and pays once.

use super::*;

fn pays(exp: i64, gold: u64) -> Purse {
    Purse {
        exp,
        gold,
        numen: 0,
        fame: 1,
    }
}

async fn traveller(name: &str) -> Story {
    let seed = Seed {
        level: 57,
        ..Seed::default()
    };
    Story::new(name, seed).await
}

/// Talks twice: what the first and the second time pay. `no` turns down what
/// is offered next.
async fn hand_in(story: &mut Story, (map, npc): (&str, &str), no: &str) -> (Purse, Purse) {
    let before = story.purse();
    story.talk(map, npc, &[no]).await;
    let first = story.gained(before);
    let before = story.purse();
    story.talk(map, npc, &[no]).await;
    (first, story.gained(before))
}

#[tokio::test]
async fn the_horse_the_shields_and_the_boars_pay_once_each() {
    // Arrange
    let mut story = traveller("江陵旅人").await;
    let nothing = story.gained(story.purse());

    // Act: the horse and its saddle.
    story.talk("江陵府", "魏信灵", &["好吧，我帮你去找"]).await;
    story.give("照夜玉狮子马", 1).await;
    story.give("银马鞍", 1).await;
    let horse = hand_in(&mut story, ("江陵府", "魏信灵"), "我现在没空").await;

    // Assert
    assert_eq!(horse, (pays(58_000, 800), nothing));
    assert_eq!((story.count("照夜玉狮子马"), story.count("银马鞍")), (0, 0));

    // Act: a letter for 侯英, who wants the shields.
    story.talk("江陵府", "魏信灵", &["好吧，我现在就去"]).await;
    assert_eq!(story.count("魏信灵的书信"), 1);
    story.talk("武陵源", "侯英", &[]).await;
    assert_eq!(
        (story.log("脱剑膝前横"), story.count("魏信灵的书信")),
        (2, 0)
    );
    story.give("双斧猪妖的盾牌", 15).await;
    let shields = hand_in(&mut story, ("武陵源", "侯英"), "我现在没空").await;

    // Assert
    assert_eq!(shields, (pays(60_500, 820), nothing));

    // Act: a letter for 朱海, who wants the boars.
    story.talk("武陵源", "侯英", &["好吧，我现在就去"]).await;
    assert_eq!(story.count("侯英的信"), 1);
    story.talk("武陵源", "朱海", &[]).await;
    assert_eq!((story.log("五岳倒为轻"), story.count("侯英的信")), (2, 0));
    story.give("现形的野猪", 18).await;
    let boars = hand_in(&mut story, ("武陵源", "朱海"), "我还忙着呢").await;

    // Assert
    assert_eq!(boars, (pays(61_000, 950), nothing));
}

#[tokio::test]
async fn the_bones_pay_once_and_more_bones_pay_nothing() {
    // Arrange
    let mut story = traveller("江陵拾骨").await;
    let nothing = story.gained(story.purse());
    story.talk("江陵府", "苏石", &["好吧，说来听听"]).await;
    story.kill("游魂", 10).await;
    story.kill("石化僵尸", 10).await;
    story.talk("江陵府", "苏石", &[]).await;
    assert_eq!(story.log("生死茫茫"), 2);

    // Act
    story.talk("江陵府", "苏石", &["好吧，你说吧"]).await;
    story.give("尸骨", 7).await;
    let bones = hand_in(&mut story, ("江陵府", "苏石"), "我现在没空").await;
    story.give("尸骨", 7).await;
    let more = hand_in(&mut story, ("江陵府", "苏石"), "我现在没空").await;

    // Assert
    assert_eq!(bones, (pays(59_000, 780), nothing));
    assert_eq!((more, story.count("尸骨")), ((nothing, nothing), 7));
}
