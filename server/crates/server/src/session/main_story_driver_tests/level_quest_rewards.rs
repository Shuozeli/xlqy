//! What some quests of 杭州城 really pay, played through their own talks.
//!
//! The original reward text of these quests was empty, said 「若干」 or named
//! another sum. The scripts below are what pays; the texts are corrected in
//! `tools/quest_text/rewards.json`, and `docs/guide/quests-loop-daily.md`
//! states the same numbers.

use super::*;

/// What a talk pays; none of these quests touches the 元神.
fn pay(exp: i64, gold: u64, fame: i32) -> Purse {
    Purse {
        exp,
        gold,
        numen: 0,
        fame,
    }
}

#[tokio::test]
async fn the_immortal_above_the_clouds_pays_once_at_the_end() {
    // Arrange
    let mut story = Story::new(
        "云上仙人奖励",
        Seed {
            level: 50,
            active: &[("云上仙人", 0)],
            vars: &[("镇妖之石", 2), ("云上仙人", 1)],
            items: &[
                ("拾骨魂魄", 10),
                ("流星魂魄", 10),
                ("鬼火魂魄", 10),
                ("神奇种子", 20),
            ],
            ..Seed::default()
        },
    )
    .await;
    let before = story.purse();

    // Act
    story.talk("武夷山", "云上仙人", &[]).await;
    story.talk("武夷山", "云上仙人", &[]).await;
    let on_the_way = story.gained(before);
    story.talk("杭州城", "梁老伯", &[]).await;

    // Assert
    assert_eq!(on_the_way, pay(0, 0, 0));
    assert_eq!(story.gained(before), pay(85_000, 1_000, 2));
}

#[tokio::test]
async fn crab_roe_pays_five_hundred_and_a_ring() {
    // Arrange
    let mut story = Story::new(
        "千金换蟹奖励",
        Seed {
            level: 43,
            logs: &[("吃在西湖", 1)],
            active: &[("千金换蟹", 0)],
            vars: &[("吃在西湖", 2), ("千金换蟹", 1)],
            items: &[("蟹黄", 10)],
            ..Seed::default()
        },
    )
    .await;
    let before = story.purse();

    // Act
    story.talk("杭州城", "许季山", &[]).await;

    // Assert
    assert_eq!(story.gained(before), pay(19_500, 500, 1));
    assert_eq!(story.count("护身戒指") + story.count("碧蓝戒指"), 1);
    assert_eq!(story.count("蟹黄"), 0);
}

#[tokio::test]
async fn the_ghost_and_the_blood_stained_clothes_pay_one_after_the_other() {
    // Arrange
    let mut story = Story::new(
        "厉鬼血衣奖励",
        Seed {
            level: 50,
            active: &[("厉鬼冤怨", 0)],
            vars: &[("厉鬼冤怨", 1)],
            items: &[("血衣", 1), ("显影草汁", 20)],
            ..Seed::default()
        },
    )
    .await;
    let before = story.purse();

    // Act: the pay-out of the ghost offers the next quest at once.
    story.talk("杭州城", "万事通", &[]).await;
    let asked = story.gained(before);
    story.talk("杭州城", "万事通", &["好的"]).await;
    let ghost = story.gained(before);
    let before_clothes = story.purse();
    story.talk("杭州城", "万事通", &[]).await;

    // Assert
    assert_eq!(asked, pay(0, 0, 0));
    assert_eq!(ghost, pay(39_000, 400, 1));
    assert_eq!(story.gained(before_clothes), pay(46_000, 600, 1));
}

/// Both ends of 武师的烦恼 begin with the 200 that 白铁匠 takes.
async fn warrior(name: &str, answer: &str) -> (Story, Purse) {
    let mut story = Story::new(
        name,
        Seed {
            level: 47,
            active: &[("武师的烦恼", 0)],
            vars: &[("武师的烦恼", 1)],
            items: &[("铁胆", 1)],
            ..Seed::default()
        },
    )
    .await;
    story.player.gold = 1_000;
    story.talk("杭州城", "武雄", &[]).await;
    let before = story.purse();
    story
        .talk("杭州城", "白铁匠", &["铁匠的烦恼任务", "给你就是了"])
        .await;
    assert_eq!((before.gold, story.player.gold), (1_000, 800));
    let before = story.purse();
    story.talk("杭州城", "武雄", &[answer]).await;
    (story, before)
}

#[tokio::test]
async fn the_warrior_gives_the_weapon_and_two_hundred() {
    // Act
    let (story, before) = warrior("武师武器奖励", "把这个武器送我").await;

    // Assert
    assert_eq!(story.gained(before), pay(40_000, 200, 1));
    let weapons = ["冰魄刀", "夜雾刀", "点金杖", "圣天杖", "雪影剑", "七星剑"];
    assert_eq!(weapons.iter().map(|name| story.count(name)).sum::<u32>(), 1);
}

#[tokio::test]
async fn the_warrior_gives_seven_hundred_instead_of_the_weapon() {
    // Act
    let (story, before) = warrior("武师仙币奖励", "给我别的东西").await;

    // Assert
    assert_eq!(story.gained(before), pay(40_000, 700, 1));
}

#[tokio::test]
async fn the_scales_pay_only_after_the_snakes() {
    // Arrange
    let mut story = Story::new(
        "鳞片毒蛇奖励",
        Seed {
            level: 46,
            active: &[("鳞片的奥秘", 1)],
            vars: &[("鳞片的奥秘", 2)],
            items: &[("蟒蛇鳞", 10)],
            ..Seed::default()
        },
    )
    .await;
    let before = story.purse();

    // Act
    story.talk("杭州城", "施老头", &[]).await;
    let scales = story.gained(before);
    for (snake, count) in [("眼镜蛇", 30), ("蝮蛇", 20), ("竹叶青", 10), ("蟒蛇王", 3)] {
        story.kill(snake, count).await;
    }
    let done = story.talk("杭州城", "施老头", &[]).await;

    // Assert
    assert!(said(&done, "辛苦你了"), "{done:?}");
    assert_eq!(scales, pay(0, 0, 0));
    assert_eq!(story.gained(before), pay(80_000, 600, 1));
}

#[tokio::test]
async fn the_melon_seller_pays_after_one_hunt() {
    // Arrange: the same order as the snakes, first the step, then the quest.
    let mut story = Story::new(
        "灭门血案奖励",
        Seed {
            level: 22,
            ..Seed::default()
        },
    )
    .await;
    let before = story.purse();

    // Act
    story.talk("杭州城", "董瓜", &["岂有此理"]).await;
    let accepted = story.log("灭门血案");
    story.kill("金匙盗贼", 20).await;
    story.kill("独眼盗贼", 3).await;
    story.talk("杭州城", "董瓜", &[]).await;

    // Assert
    assert_eq!(accepted, 1);
    assert_eq!(story.gained(before), pay(5_800, 120, 1));
    assert_eq!(story.log("灭门血案"), 2);
}

/// 行者之路 once, with `done` loop quests already finished today.
async fn traveller(name: &str, done: i32) -> (Purse, i32) {
    let mut story = Story::new(
        name,
        Seed {
            level: 58,
            ..Seed::default()
        },
    )
    .await;
    let accept = ["开始下一步", "需要.", "行者之路", "接受"];
    story.talk("江陵府", "钟步修", &accept).await;
    assert_eq!(story.log("行者之路"), 0, "accepted");
    crate::task_state::set_source_value(&mut story.player, "Day", "循环活动", done).unwrap();
    for boar in ["狼牙猪妖", "白猪妖", "黑猪妖", "黑狼妖", "双斧猪妖"] {
        story.kill(boar, 3).await;
    }
    let before = story.purse();
    story.talk("江陵府", "钟步修", &["开始下一步", "提交."]).await;
    let today = crate::task_state::source_value(&story.player, "Day", "循环活动");
    (story.gained(before), today)
}

#[tokio::test]
async fn the_traveller_pays_the_money_ten_times_a_day_at_most() {
    // Act
    let tenth = traveller("行者第十次", 9).await;
    let eleventh = traveller("行者第十一次", 10).await;

    // Assert
    assert_eq!(tenth, (pay(22_800, 860, 0), 10));
    assert_eq!(eleventh, (pay(0, 0, 0), 10));
}

/// A character of an older version: adding the quest had set its step back to
/// 0. It needs no repair, only the second hunt it needed before.
#[tokio::test]
async fn whoever_was_set_back_hunts_once_more_and_is_paid() {
    // Arrange
    let mut story = Story::new(
        "灭门血案卡住",
        Seed {
            level: 22,
            ..Seed::default()
        },
    )
    .await;
    story.talk("杭州城", "董瓜", &["岂有此理"]).await;
    let quest = "灭门血案";
    crate::task_state::activate_from_source(&mut story.player, quest, quest, 0, false).unwrap();
    let before = story.purse();
    let mut after_a_hunt = Vec::new();

    // Act
    for _ in 0..2 {
        story.kill("金匙盗贼", 20).await;
        story.kill("独眼盗贼", 3).await;
        story.talk("杭州城", "董瓜", &[]).await;
        after_a_hunt.push((story.gained(before), story.log(quest)));
    }

    // Assert
    assert_eq!(after_a_hunt, [(pay(0, 0, 0), 1), (pay(5_800, 120, 1), 2)]);
}
