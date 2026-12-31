//! 第二章 arcs driven end to end through the selected scripts: the
//! 【错落江湖－仙】 middle, the rest of 【天外飞仙－仙】, 【飞飞仙女－仙】 and the
//! 魔 side (【错落江湖－魔】, 【魔界四将－魔】, 【潇湘五丑－魔】).

use super::*;

impl Story {
    /// Fixture for the fight a script `NpcAttack` starts: once the converted
    /// talk NPC sheds its target (killed and reloaded, or the player stepped
    /// away), `maintain_npc_targets` reloads its template action/profile and
    /// it is talkable again. Kill credit itself still goes through
    /// [`Story::kill`].
    async fn end_fight(&mut self, map: &str, npc: &str) {
        let mut world = self.world.lease().await;
        let instance = world
            .maps
            .get_mut(map)
            .unwrap()
            .npcs
            .iter_mut()
            .find(|candidate| candidate.template.name == npc)
            .unwrap_or_else(|| panic!("{npc} is not placed on {map}"));
        assert_eq!(
            instance.source_action, 2,
            "{npc} was not converted by NpcAttack"
        );
        instance.clear_target();
        instance.state = EntityState::Stand;
        instance.source_action = instance.template.source_action;
        instance.entity_kind = instance.template.entity_kind;
        instance.interaction = instance.template.interaction;
    }

    /// Fixture for the 4-tick 符 preparation: let it elapse, then run the
    /// same `complete_pending_item_use` the tick loop calls.
    pub(super) async fn finish_item_preparation(&mut self) -> Vec<String> {
        self.player
            .pending_item_use
            .as_mut()
            .expect("an item is being prepared")
            .ticks_remaining = 0;
        let mut bytes = crate::session::Out::new();
        crate::session::complete_pending_item_use(
            &self.account,
            &mut self.revision,
            &mut self.player,
            &self.world,
            &mut bytes,
            &mut None,
            &mut self.visibility,
        )
        .await
        .expect("complete pending item use");
        let frames = decoded(&crate::session::outgoing::wire_bytes(&bytes));
        self.walk(frames, &[]).await
    }
}

/// 【错落江湖－仙】 middle: 华大官人.txt:40-67 opens 悬壶济世, 69-107 with
/// 悬壶济世.txt:3-46 (`RunScript` back to 华大官人) offers 绿野仙踪 at
/// 113-137; 飞飞仙女.txt:8-49 and 华大猛.txt:22-30 drive 绿野仙踪.txt to 5.
#[tokio::test]
async fn immortal_herbs_and_green_wilds_follow_source_scripts() {
    // Arrange: 千里江陵.txt has closed (华大官人.txt:37 gates on `<< 2`).
    let mut story = Story::new(
        xlqy3_shared::tr!("悬壶济世驱动"),
        Seed {
            vars: &[("千里江陵", 2)],
            logs: &[("千里江陵", 2)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;
    const HERBS: [(&str, u16); 6] = [
        ("乌蔹莓", 8),
        ("芍药", 8),
        ("薄荷", 8),
        ("五倍子", 6),
        ("天麻", 6),
        ("防风", 6),
    ];

    // Act / Assert: 华大官人.txt:52-58.
    let lines = story
        .talk("江陵府", "华大官人", &[xlqy3_shared::tr!("这有何难")])
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("乌蔹莓、芍药、薄荷各8份")),
        "{lines:?}"
    );
    assert_eq!(story.var("悬壶济世"), 1);
    assert!(story.player.task_state.records.contains_key("悬壶济世"));
    // 华大官人.txt:76-78 while short.
    let lines = story.talk("江陵府", "华大官人", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("乌蔹莓不够啊")), "{lines:?}");

    // 华大官人.txt:100-106 -> 悬壶济世.txt:36-46 -> RunScript 华大官人.txt:113-131.
    for (herb, count) in HERBS {
        story.give(herb, count).await;
    }
    let before = story.purse();
    let lines = story
        .talk("江陵府", "华大官人", &[xlqy3_shared::tr!("义不容辞")])
        .await;
    assert!(said(&lines, xlqy3_shared::tr!("真是雪中送炭")), "{lines:?}");
    assert!(
        said(&lines, xlqy3_shared::tr!("运药材的是一辆大车和四个伙计")),
        "{lines:?}"
    );
    for (herb, _) in HERBS {
        assert_eq!(story.count(herb), 0, "{herb} must be taken");
    }
    // 悬壶济世.txt pays nothing.
    assert_eq!(story.gained(before).exp, 0);
    assert_eq!((story.var("悬壶济世"), story.log("悬壶济世")), (2, 1));
    assert_eq!(story.var("绿野仙踪"), 1);
    let lines = story.talk("江陵府", "华大官人", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("可曾打听到车队的行踪")),
        "{lines:?}"
    );

    // 飞飞仙女.txt:8-17 -> 绿野仙踪.txt:4-7.
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("容不得你这个妖女作孽")),
        "{lines:?}"
    );
    assert_eq!((story.var("绿野仙踪"), story.log("绿野仙踪")), (2, 1));
    // 飞飞仙女.txt:21-24 re-attacks until the kill lands.
    story.end_fight("武陵源", "飞飞仙女").await;
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("你...我...")), "{lines:?}");
    assert_eq!(story.var("绿野仙踪"), 2);

    // 飞飞仙女.txt:26-37 -> 绿野仙踪.txt:10-17 (`GetKillNum($飞飞仙女)`).
    story.end_fight("武陵源", "飞飞仙女").await;
    story.kill("飞飞仙女", 1).await;
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("华－大－猛")), "{lines:?}");
    assert_eq!((story.var("绿野仙踪"), story.log("绿野仙踪")), (3, 2));

    // 华大猛.txt:22-29 -> 绿野仙踪.txt:20-23.
    let lines = story.talk("武陵源", "华大猛", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("这么说，我错怪她了")),
        "{lines:?}"
    );
    assert_eq!((story.var("绿野仙踪"), story.log("绿野仙踪")), (4, 3));
    let lines = story.talk("武陵源", "华大猛", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("赶紧给侠女道歉去吧")),
        "{lines:?}"
    );

    // 飞飞仙女.txt:45-48 -> 绿野仙踪.txt:26-30.
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;

    assert!(
        said(&lines, xlqy3_shared::tr!("我现在要打坐调息")),
        "{lines:?}"
    );
    assert_eq!((story.var("绿野仙踪"), story.log("绿野仙踪")), (5, 4));
    // 华大猛.txt:38-47 now offers 荒原护法.
    let lines = story
        .talk("武陵源", "华大猛", &[xlqy3_shared::tr!("这就不关我的事了")])
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("女侠和我们岂不是性命不保")),
        "{lines:?}"
    );
}

/// 【天外飞仙－仙】 霹雳黄雷: 黄雷子.txt:32-47 accepts, 50-66 trades 雷电杵
/// through 霹雳黄雷奖励.txt:3-12 and points at 兰溪子 (line 70-72).
#[tokio::test]
async fn immortal_thunder_pestle_follows_huangleizi_proc_a() {
    // Arrange: 尽释前嫌.txt closed (黄雷子.txt:27 gates on `<< 4`).
    let mut story = Story::new(
        xlqy3_shared::tr!("霹雳黄雷驱动"),
        Seed {
            vars: &[("尽释前嫌", 4)],
            logs: &[("尽释前嫌", 3)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 黄雷子.txt:33-46.
    let lines = story.talk("江陵府", "黄雷子", &[]).await;
    assert!(said(&lines, "魔猴崽"), "{lines:?}");
    assert_eq!(story.var("霹雳黄雷"), 1);
    assert!(story.player.task_state.records.contains_key("霹雳黄雷"));
    let lines = story.talk("江陵府", "黄雷子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("闪开，别来烦我")),
        "{lines:?}"
    );

    // 魔猴崽 drops 雷电杵 (掉落 2: 霹雳黄雷, seeded); 黄雷子.txt:56-66.
    story.give("雷电杵", 1).await;
    let lines = story.talk("江陵府", "黄雷子", &[]).await;

    assert!(
        said(
            &lines,
            xlqy3_shared::tr!("现在借给<color=255,128,64>兰溪子")
        ),
        "{lines:?}"
    );
    assert_eq!(story.count("雷电杵"), 0);
    assert_eq!((story.var("霹雳黄雷"), story.log("霹雳黄雷")), (2, 1));
    let lines = story.talk("江陵府", "黄雷子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("江陵府外的兰溪子")),
        "{lines:?}"
    );
}

/// 【天外飞仙－仙】 坐地取利 and 捕风捉影: 黑炎子.txt:31-96 with
/// 坐地取利奖励.txt, then 赤风子.txt:32-87 with 捕风捉影奖励.txt:5-18.
#[tokio::test]
async fn immortal_white_crane_terrace_follows_heiyanzi_and_chifengzi() {
    // Arrange: 其人之道 closed (黑炎子.txt:26 gates on `<< 4`).
    let mut story = Story::new(
        xlqy3_shared::tr!("坐地取利驱动"),
        Seed {
            vars: &[
                ("尽释前嫌", 4),
                ("霹雳黄雷", 2),
                ("鹤发顽童", 2),
                ("其人之道", 4),
            ],
            logs: &[("霹雳黄雷", 1), ("鹤发顽童", 2), ("其人之道", 3)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 赤风子.txt:26-28 before 坐地取利 closes.
    let lines = story.talk("江陵府", "赤风子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("又能多收集一件趣事了")),
        "{lines:?}"
    );

    // 黑炎子.txt:45-51.
    let lines = story
        .talk("江陵府", "黑炎子", &[xlqy3_shared::tr!("好吧，一言为定")])
        .await;
    assert!(said(&lines, xlqy3_shared::tr!("二十颗人蛇丹")), "{lines:?}");
    assert_eq!(story.var("坐地取利"), 1);
    let lines = story.talk("江陵府", "黑炎子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("人蛇丹的数量不够啊")),
        "{lines:?}"
    );

    // 黑炎子.txt:68-77 -> 坐地取利奖励.txt:5-12.
    story.give("人蛇丹", 20).await;
    let lines = story.talk("江陵府", "黑炎子", &[]).await;
    assert!(
        said(
            &lines,
            xlqy3_shared::tr!("由一群<color=255,128,64>白虎</color>看管")
        ),
        "{lines:?}"
    );
    assert_eq!(story.count("人蛇丹"), 0);
    assert_eq!((story.var("坐地取利"), story.log("坐地取利")), (2, 1));

    // 黑炎子.txt:87-94 -> 坐地取利奖励.txt:15-23.
    story.give("玄天炉", 1).await;
    let lines = story.talk("江陵府", "黑炎子", &[]).await;
    assert!(
        said(
            &lines,
            xlqy3_shared::tr!("你去找我的老兄<color=255,128,64>赤风子")
        ),
        "{lines:?}"
    );
    assert_eq!(story.count("玄天炉"), 0);
    assert_eq!((story.var("坐地取利"), story.log("坐地取利")), (3, 2));

    // 赤风子.txt:48-63.
    let lines = story
        .talk(
            "江陵府",
            "赤风子",
            &[xlqy3_shared::tr!("说说白坤子被戏弄的事")],
        )
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("20页《江湖笑料集》残页")),
        "{lines:?}"
    );
    assert_eq!(story.var("捕风捉影"), 1);
    let lines = story.talk("江陵府", "赤风子", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("就这么几页")), "{lines:?}");

    // 赤风子.txt:80-85 -> 捕风捉影奖励.txt:10-16.
    story.give("《江湖笑料集》残页", 20).await;
    let before = story.purse();
    let lines = story.talk("江陵府", "赤风子", &[]).await;

    assert!(
        said(&lines, xlqy3_shared::tr!("白鹤台给你，记得还回来啊")),
        "{lines:?}"
    );
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 240_000,
            gold: 4_500,
            numen: 4_500,
            fame: 10,
        }
    );
    assert_eq!(story.count("《江湖笑料集》残页"), 0);
    assert_eq!(story.count("白鹤台"), 1);
    assert_eq!((story.var("捕风捉影"), story.log("捕风捉影")), (2, 1));
    // 赤风子.txt:89-93 until 凡尘仙女 closes.
    let lines = story.talk("江陵府", "赤风子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("快送到飞飞仙女那里去吧")),
        "{lines:?}"
    );
}

/// Live copies of `npc` on `map`. Quest kill targets listed in the remake
/// overlay (`world::quest_target_spawns`: 凶鬼, 刀隼, 九尾狐, 无头战魔,
/// 华仁, 华府家丁, 无头魔, 雷兽, 寒冰尸魔, 白虎煞神, 锤象魔, ...) are fixed
/// spawns: the step's script `AddNpc`/`AddPosNpc` is suppressed, so these counts
/// are the overlay's fixed copies, not the source summon count.
fn npc_count(world: &crate::world::World, map: &str, npc: &str) -> usize {
    world.maps[map]
        .npcs
        .iter()
        .filter(|candidate| candidate.template.name == npc && candidate.is_alive())
        .count()
}

/// 【飞飞仙女－仙】 凡尘仙女: 飞飞仙女.txt:101-131 -> 凡尘仙女.txt:11-19, the
/// 元魄珠 item script (物品\元魄珠.txt:2-5 -> RunScript 飞飞.txt:3-11 ->
/// 凡尘仙女.txt:21-36) summons three 凶鬼, and 飞飞仙女.txt:141-155 ->
/// 凡尘仙女.txt:38-48 closes it. The `Return` on line 137 belongs to the
/// `If($凡尘仙女==0)` block (its EndIf is line 138; the line-95 block stays
/// open), so KmScript::DoIf's nested skip (blade2 KmScript.cpp:158-176)
/// reaches line 141.
#[tokio::test]
async fn immortal_mortal_fairy_summons_ghosts_and_closes_through_source_scripts() {
    // Arrange: 捕风捉影 closed with all three 飞仙台 carried.
    let mut story = Story::new(
        xlqy3_shared::tr!("凡尘仙女驱动"),
        Seed {
            vars: &[("尽释前嫌", 4), ("捕风捉影", 2)],
            logs: &[("尽释前嫌", 3), ("捕风捉影", 1)],
            items: &[("白鹤台", 1), ("青雉台", 1), ("铜雀台", 1)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 飞飞仙女.txt:116-129 -> 凡尘仙女.txt:12-19.
    let lines = story
        .talk(
            "武陵源",
            "飞飞仙女",
            &[xlqy3_shared::tr!("当然愿意，我不怕吃苦")],
        )
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("这颗元魄珠给你")),
        "{lines:?}"
    );
    assert_eq!((story.var("凡尘仙女"), story.log("凡尘仙女")), (1, 1));
    for terrace in ["白鹤台", "青雉台", "铜雀台"] {
        assert_eq!(story.count(terrace), 0, "{terrace} must be taken");
    }
    assert_eq!(story.count("元魄珠"), 1);

    // 元魄珠.txt:3-5 -> 飞飞.txt:4-10 -> 凡尘仙女.txt:27-35.
    let lines = story.use_item("元魄珠", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("仙魄和仙血很容易把它们招来")),
        "{lines:?}"
    );
    assert_eq!((story.var("凡尘仙女"), story.log("凡尘仙女")), (2, 2));
    assert_eq!(story.count("元魄珠"), 0);
    assert_eq!(npc_count(&*story.world.lease().await, "武陵源", "凶鬼"), 3);
    // 飞飞仙女.txt:142-145 -> 凡尘一.txt:7-16 while the ghosts live.
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("小心身后")), "{lines:?}");
    assert_eq!(story.var("凡尘仙女"), 2);

    // 飞飞仙女.txt:147-154 -> 凡尘仙女.txt:38-48.
    story.kill("凶鬼", 3).await;
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;

    assert!(
        said(&lines, xlqy3_shared::tr!("你快来江陵府找我")),
        "{lines:?}"
    );
    assert_eq!((story.var("凡尘仙女"), story.log("凡尘仙女")), (3, 3));
}

/// 【飞飞仙女－仙】 往日重现 offer: 飞飞仙女.txt:165-168 -> Proc A 174-196 ->
/// 往日重现.txt:2-15 (level >= 60) hands over 流光石.
#[tokio::test]
async fn immortal_fairy_offers_past_replay_after_old_friend() {
    // Arrange
    let mut story = Story::new(
        xlqy3_shared::tr!("往日重现入口"),
        Seed {
            vars: &[
                ("尽释前嫌", 4),
                ("捕风捉影", 2),
                ("凡尘仙女", 3),
                ("他乡故知", 3),
            ],
            logs: &[("凡尘仙女", 3), ("他乡故知", 3)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;

    // Act
    let lines = story
        .talk("武陵源", "飞飞仙女", &[xlqy3_shared::tr!("姐姐尽管吩咐")])
        .await;

    // Assert
    assert!(
        said(&lines, xlqy3_shared::tr!("我已经把时间调好了")),
        "{lines:?}"
    );
    assert_eq!((story.var("往日重现"), story.log("往日重现")), (1, 1));
    assert_eq!(story.count("流光石"), 1);
    assert!(story.player.task_state.records.contains_key("往日重现"));
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("快到衡山寻找梦影石")),
        "{lines:?}"
    );
}

/// 【飞飞仙女－仙】 神归仙界, the arc's last task: 飞飞仙女.txt:159-161 ->
/// Proc B 215-304 with 神归仙界.txt and the 通灵珠 item script
/// (物品\通灵珠.txt:8-15 summons the four 武当山 monsters).
#[tokio::test]
async fn immortal_return_to_heaven_pays_arc_reward_through_source_scripts() {
    // Arrange: 往日重现.txt:53-57 has run.
    let mut story = Story::new(
        xlqy3_shared::tr!("神归仙界驱动"),
        Seed {
            vars: &[
                ("尽释前嫌", 4),
                ("捕风捉影", 2),
                ("凡尘仙女", 3),
                ("往日重现", 5),
            ],
            logs: &[("凡尘仙女", 3), ("往日重现", 5)],
            items: &[("五色仙石之仙", 1)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: Proc B 232-242 -> 神归仙界.txt:7-10.
    let lines = story
        .talk("武陵源", "飞飞仙女", &[xlqy3_shared::tr!("好吧！")])
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("巨狰魔和血爪妖")),
        "{lines:?}"
    );
    assert_eq!((story.var("神归仙界"), story.log("神归仙界")), (1, 1));
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("你还想骗我")), "{lines:?}");

    // Proc B 269-277 -> 神归仙界.txt:12-32.
    for (monster, count) in [
        ("巨狰魔", 8),
        ("血爪妖", 8),
        ("白骨女妖", 5),
        ("无头战甲魔", 5),
    ] {
        story.kill(monster, count).await;
    }
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;
    assert!(said(&lines, "通灵珠"), "{lines:?}");
    assert_eq!((story.var("神归仙界"), story.log("神归仙界")), (2, 2));
    assert_eq!(story.count("通灵珠"), 1);

    // 通灵珠.txt:9-15 summons one of each and consumes the pearl.
    story.use_item("通灵珠", &[]).await;
    {
        let world = story.world.lease().await;
        for monster in ["青面羊魔", "血幽魂", "无头行尸", "石化僵尸"] {
            assert!(npc_count(&world, "武陵源", monster) >= 1, "{monster}");
        }
    }
    assert_eq!(story.count("通灵珠"), 0);

    // Proc B 298-304 -> 神归仙界.txt:34-66.
    for monster in ["青面羊魔", "血幽魂", "无头行尸", "石化僵尸"] {
        story.kill(monster, 1).await;
    }
    let before = story.purse();
    let lines = story.talk("武陵源", "飞飞仙女", &[]).await;

    assert!(
        said(&lines, xlqy3_shared::tr!("元神已经回到天上了吗")),
        "{lines:?}"
    );
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 440_000,
            gold: 8_100,
            numen: 8_100,
            fame: 10,
        }
    );
    assert_eq!((story.var("神归仙界"), story.log("神归仙界")), (3, 3));
    // The 仙 stone stays with the player (line 299-300).
    assert_eq!(story.count("五色仙石之仙"), 1);
}

/// 【飞飞仙女－仙】 虎煞淫威 and 他乡故知 from a seeded 凡尘仙女=3 (see the
/// its closing test): 赤风子.txt:96-150 with 虎煞淫威.txt, then 韩闯.txt:93-161
/// with 他乡故知.txt / 他乡一.txt.
#[tokio::test]
async fn immortal_tiger_letter_and_old_friend_follow_source_scripts() {
    // Arrange
    let mut story = Story::new(
        xlqy3_shared::tr!("虎煞淫威驱动"),
        Seed {
            vars: &[
                ("尽释前嫌", 4),
                ("坐地取利", 3),
                ("捕风捉影", 2),
                ("凡尘仙女", 3),
            ],
            logs: &[("坐地取利", 2), ("捕风捉影", 1), ("凡尘仙女", 3)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 赤风子.txt:109-120 -> 虎煞淫威.txt:3-6.
    let lines = story
        .talk(
            "江陵府",
            "赤风子",
            &[xlqy3_shared::tr!("事到如今，大家共赴难关吧")],
        )
        .await;
    assert!(said(&lines, xlqy3_shared::tr!("把书信劫回来")), "{lines:?}");
    assert_eq!((story.var("虎煞淫威"), story.log("虎煞淫威")), (1, 1));
    let lines = story.talk("江陵府", "赤风子", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("告急信呢")), "{lines:?}");

    // 凶僧 drops 告急信 (seeded); 赤风子.txt:136-148 -> 虎煞淫威.txt:8-18.
    story.give("告急信", 1).await;
    let lines = story.talk("江陵府", "赤风子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("往黄鹤楼那边去了")),
        "{lines:?}"
    );
    assert_eq!((story.var("虎煞淫威"), story.log("虎煞淫威")), (2, 2));
    assert_eq!(story.count("告急信"), 0);

    // 韩闯.txt:100-107 -> 他乡故知.txt:7-18 summons four 夜叉.
    let lines = story
        .talk(
            "江陵府",
            "韩闯",
            &[xlqy3_shared::tr!("我和你并肩解决这些妖怪")],
        )
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("这些怪物很棘手")),
        "{lines:?}"
    );
    assert_eq!((story.var("他乡故知"), story.log("他乡故知")), (1, 1));
    assert_eq!(npc_count(&*story.world.lease().await, "江陵府", "夜叉"), 4);
    let lines = story.talk("江陵府", "韩闯", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("你快点消灭他们啊")), "{lines:?}");

    // 韩闯.txt:123-128 -> 他乡故知.txt:20-33. Line 31 is the malformed
    // `SetTaskVar($他乡故知,2)s`; GetParam stops at `)` so it still writes 2.
    story.kill("夜叉", 4).await;
    let lines = story.talk("江陵府", "韩闯", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("华中之眼")), "{lines:?}");
    assert_eq!((story.var("他乡故知"), story.log("他乡故知")), (2, 2));
    {
        let world = story.world.lease().await;
        assert_eq!(npc_count(&world, "江陵府", "刀隼"), 3);
        assert_eq!(npc_count(&world, "江陵府", "九尾狐"), 2);
    }

    // 韩闯.txt:143-159 -> 他乡故知.txt:35-50.
    story.kill("刀隼", 2).await;
    story.kill("九尾狐", 1).await;
    let before = story.purse();
    let lines = story.talk("江陵府", "韩闯", &[]).await;

    assert!(
        said(&lines, xlqy3_shared::tr!("飞飞仙女那边怎么样了")),
        "{lines:?}"
    );
    assert_eq!((story.var("他乡故知"), story.log("他乡故知")), (3, 3));
    assert_eq!(story.gained(before).exp, 0);
}

/// 【飞飞仙女－仙】 往日重现 past its unreachable offer (seeded at 1 with
/// 流光石): 梦影石.txt:11-21, 虬髯道人.txt:8-30, 李旺年.txt:8-17 and
/// 虬髯道人.txt:33-50 drive 往日重现.txt:17-59 to 五色仙石之仙.
#[tokio::test]
async fn immortal_past_replay_recovers_immortal_stone_through_source_scripts() {
    // Arrange: 往日重现.txt:11-15 would have handed over 流光石.
    let mut story = Story::new(
        xlqy3_shared::tr!("往日重现驱动"),
        Seed {
            vars: &[("他乡故知", 3), ("往日重现", 1)],
            logs: &[("他乡故知", 3), ("往日重现", 1)],
            items: &[("流光石", 1)],
            level: 65,
            path: AscPath::Immortal,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 梦影石.txt:18-21 -> 往日重现.txt:17-24.
    let lines = story.talk("衡山", "梦影石", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("果然回到从前了")),
        "{lines:?}"
    );
    assert_eq!((story.var("往日重现"), story.log("往日重现")), (2, 2));

    // 虬髯道人.txt:14-29 -> 往日重现.txt:26-29.
    let lines = story.talk("衡山", "虬髯道人", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("住手！")), "{lines:?}");
    assert_eq!((story.var("往日重现"), story.log("往日重现")), (3, 3));
    story.end_fight("衡山", "李旺年").await;

    // 李旺年.txt:13-16 -> 往日重现.txt:31-46 summons four 无头战魔.
    story.kill("李旺年", 1).await;
    let lines = story.talk("衡山", "李旺年", &[]).await;
    assert!(said(&lines, "寒冰尸魔"), "{lines:?}");
    assert_eq!((story.var("往日重现"), story.log("往日重现")), (4, 4));
    assert_eq!(
        npc_count(&*story.world.lease().await, "衡山", "无头战魔"),
        4
    );

    // 虬髯道人.txt:39-49 -> 往日重现.txt:48-59.
    story.kill("无头战魔", 4).await;
    let lines = story.talk("衡山", "虬髯道人", &[]).await;

    assert!(
        said(&lines, xlqy3_shared::tr!("时间的逆转不能挽回已死的人")),
        "{lines:?}"
    );
    assert_eq!((story.var("往日重现"), story.log("往日重现")), (5, 5));
    assert_eq!((story.count("流光石"), story.count("五色仙石之仙")), (0, 1));
}

/// 【错落江湖－魔】 魔途献艺 completion: 华福.txt:6-22 -> 魔途献艺.txt:16-27
/// summons the caravan guards on 武当山, 华福.txt:34-40 -> 30-42 yields
/// 大包药材 and 五损魔君.txt:58-70 -> 44-57 opens 清理门户.
#[tokio::test]
async fn demon_caravan_raid_completes_and_opens_house_cleaning() {
    // Arrange: 五损魔君.txt:35-37 -> 魔途献艺.txt:11-14 has run.
    let mut story = Story::new(
        xlqy3_shared::tr!("魔途献艺驱动"),
        Seed {
            vars: &[("曲径通幽", 1), ("爱财如命", 8), ("魔途献艺", 2)],
            logs: &[("曲径通幽", 2), ("爱财如命", 7), ("魔途献艺", 1)],
            level: 65,
            path: AscPath::Demon,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 五损魔君.txt:42-47 without the herbs.
    let lines = story.talk("江陵府", "五损魔君", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("快去武当山给我洗劫药材车去")),
        "{lines:?}"
    );

    // 华福.txt:7-21 -> 魔途献艺.txt:17-26.
    let lines = story.talk("武当山", "华福", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("华仁大哥来了")), "{lines:?}");
    assert_eq!((story.var("魔途献艺"), story.log("魔途献艺")), (3, 2));
    {
        let world = story.world.lease().await;
        assert_eq!(npc_count(&world, "武当山", "华仁"), 1);
        assert_eq!(npc_count(&world, "武当山", "华府家丁"), 3);
    }
    // 华禄.txt:24-27 -> 魔途献艺一.txt:18-21 before 华仁 falls.
    let lines = story.talk("武当山", "华禄", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("华仁大哥来了")), "{lines:?}");
    assert_eq!(story.var("魔途献艺"), 3);

    // 华福.txt:34-40 -> 魔途献艺.txt:30-42.
    story.kill("华仁", 1).await;
    story.kill("华府家丁", 3).await;
    let lines = story.talk("武当山", "华福", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("这些药材我收下了")),
        "{lines:?}"
    );
    assert_eq!((story.var("魔途献艺"), story.log("魔途献艺")), (4, 3));
    assert_eq!(story.count("大包药材"), 1);

    // 五损魔君.txt:64-69 -> 魔途献艺.txt:44-57.
    let lines = story.talk("江陵府", "五损魔君", &[]).await;

    assert!(
        said(&lines, xlqy3_shared::tr!("你最晚出发却最早回来")),
        "{lines:?}"
    );
    assert_eq!((story.var("魔途献艺"), story.log("魔途献艺")), (5, 4));
    assert_eq!(story.count("大包药材"), 0);
    assert_eq!(story.var("清理门户"), 1);
}

/// 【错落江湖－魔】 清理门户 then 兴风作浪: 五损魔君.txt:77-144 with
/// 清理门户.txt and 赤魔侯.txt:6-37, then 五损魔君.txt:149-202, 郭督军.txt
/// and 兴风作浪.txt:12-103 (the arc reward).
#[tokio::test]
async fn demon_house_cleaning_and_stirring_trouble_follow_source_scripts() {
    // Arrange: 魔途献艺.txt:51-56 has just run.
    let mut story = Story::new(
        xlqy3_shared::tr!("清理门户驱动"),
        Seed {
            vars: &[("爱财如命", 8), ("魔途献艺", 5), ("清理门户", 1)],
            logs: &[("爱财如命", 7), ("魔途献艺", 4)],
            level: 65,
            path: AscPath::Demon,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 五损魔君.txt:79-94 -> 清理门户.txt:11-14.
    let lines = story
        .talk(
            "江陵府",
            "五损魔君",
            &[xlqy3_shared::tr!("晚辈明白，晚辈这就把药材如数夺回来")],
        )
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("敢和我们魔界作对")),
        "{lines:?}"
    );
    assert_eq!((story.var("清理门户"), story.log("清理门户")), (2, 1));
    assert!(story.player.task_state.records.contains_key("清理门户"));
    story.kill("马贼", 13).await;
    let lines = story.talk("江陵府", "五损魔君", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("难道你怕了吗")), "{lines:?}");

    // 五损魔君.txt:104-123 -> 清理门户.txt:16-25 at the 14th kill.
    story.kill("马贼", 1).await;
    let lines = story.talk("江陵府", "五损魔君", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("金蝉脱壳")), "{lines:?}");
    assert_eq!((story.var("清理门户"), story.log("清理门户")), (3, 2));

    // 赤魔侯.txt:7-13 attacks, 15-35 -> 清理门户.txt:28-38 after the kill.
    let lines = story.talk("江陵府", "赤魔侯", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("人人能捏的软柿子")),
        "{lines:?}"
    );
    story.end_fight("江陵府", "赤魔侯").await;
    story.kill("赤魔侯", 1).await;
    let lines = story.talk("江陵府", "赤魔侯", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("歃血为盟")), "{lines:?}");
    assert_eq!((story.var("清理门户"), story.log("清理门户")), (4, 3));
    assert_eq!(story.count("赤魔牙"), 1);

    // 五损魔君.txt:136-141 -> 清理门户.txt:41-55.
    let lines = story.talk("江陵府", "五损魔君", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("你果然是我的得力干将")),
        "{lines:?}"
    );
    assert_eq!((story.var("清理门户"), story.log("清理门户")), (5, 4));
    assert_eq!(story.count("赤魔牙"), 0);
    assert_eq!(story.var("兴风作浪"), 1);

    // 五损魔君.txt:151-172 -> 兴风作浪.txt:12-16.
    let lines = story
        .talk(
            "江陵府",
            "五损魔君",
            &[xlqy3_shared::tr!("那个贼秃三番五次惹我")],
        )
        .await;
    assert!(said(&lines, xlqy3_shared::tr!("属下遵命")), "{lines:?}");
    assert_eq!((story.var("兴风作浪"), story.log("兴风作浪")), (2, 1));
    assert_eq!(story.count("人皮面具"), 1);

    // 郭督军.txt:7-15 -> 兴风作浪.txt:18-25.
    let lines = story.talk("江陵府", "郭督军", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("夜闯督军府")), "{lines:?}");
    assert_eq!((story.var("兴风作浪"), story.log("兴风作浪")), (3, 2));
    assert_eq!(story.count("人皮面具"), 0);

    // 郭督军.txt:26-37 -> 兴风作浪.txt:29-38.
    story.end_fight("江陵府", "郭督军").await;
    story.kill("郭督军", 1).await;
    let lines = story.talk("江陵府", "郭督军", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("好硬的爪子！来人")),
        "{lines:?}"
    );
    assert_eq!((story.var("兴风作浪"), story.log("兴风作浪")), (4, 3));

    // 郭督军.txt:80-93 -> 兴风作浪.txt:41-61.
    for guard in ["卫兵甲", "卫兵乙", "卫兵丙", "卫兵丁"] {
        story.kill(guard, 1).await;
    }
    let lines = story.talk("江陵府", "郭督军", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("伏魔队何在")), "{lines:?}");
    assert_eq!((story.var("兴风作浪"), story.log("兴风作浪")), (5, 4));

    // 郭督军.txt:139-145 -> 兴风作浪.txt:63-84.
    for member in ["伏魔队员甲", "伏魔队员乙", "伏魔队员丙", "伏魔队员丁"] {
        story.kill(member, 1).await;
    }
    let lines = story.talk("江陵府", "郭督军", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("不必追了")), "{lines:?}");
    assert_eq!((story.var("兴风作浪"), story.log("兴风作浪")), (6, 5));

    // 五损魔君.txt:194-200 -> 兴风作浪.txt:86-102.
    let before = story.purse();
    let lines = story.talk("江陵府", "五损魔君", &[]).await;

    assert!(
        said(&lines, xlqy3_shared::tr!("从他开始入手应该容易些")),
        "{lines:?}"
    );
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 290_000,
            gold: 5_200,
            numen: 5_200,
            fame: 10,
        }
    );
    assert_eq!((story.var("兴风作浪"), story.log("兴风作浪")), (7, 6));
}

const HENCHMEN: [&str; 6] = [
    "魔人手下甲",
    "魔人手下乙",
    "魔人手下丙",
    "魔人手下丁",
    "魔人手下戊",
    "魔人手下己",
];

/// 【潇湘五丑－魔】 end to end after 兴风作浪 (log 6): 兰溪子.txt Proc B
/// (花露凝心), 白坤子.txt Proc B (有怨必报, 长舌八卦 1), 黄雷子.txt Proc B
/// (黄雷入魔), 赤风子.txt Proc B and 周生.txt (长舌八卦), then 黑炎子.txt:248-299
/// with 尸鬼魔人.txt Proc B (死债生讨) and its reward script.
#[tokio::test]
async fn demon_five_clowns_join_through_source_scripts() {
    // Arrange
    let mut story = Story::new(
        xlqy3_shared::tr!("潇湘五丑驱动"),
        Seed {
            vars: &[
                ("曲径通幽", 1),
                ("爱财如命", 8),
                ("魔途献艺", 5),
                ("清理门户", 5),
                ("兴风作浪", 7),
            ],
            logs: &[
                ("爱财如命", 7),
                ("魔途献艺", 4),
                ("清理门户", 4),
                ("兴风作浪", 6),
            ],
            level: 65,
            path: AscPath::Demon,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 兰溪子.txt:79-91, 华大官人.txt:171-182 names the recipe.
    let lines = story
        .talk("江陵府", "兰溪子", &[xlqy3_shared::tr!("好，哪个地方痒")])
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("华大官人开的那个")),
        "{lines:?}"
    );
    assert_eq!(story.var("花露凝心"), 1);
    let lines = story.talk("江陵府", "华大官人", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("配方是五份薄荷")),
        "{lines:?}"
    );
    // 兰溪子.txt:105-119 -> 花露凝心的奖励.txt:11-20.
    story.give("清凉花露", 1).await;
    let lines = story.talk("江陵府", "兰溪子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("下一个就去找白坤子吧")),
        "{lines:?}"
    );
    assert_eq!((story.var("花露凝心"), story.log("花露凝心")), (2, 1));
    assert_eq!(story.count("清凉花露"), 0);

    // 白坤子.txt:152-163, then 182-184 -> 有怨必报的奖励.txt:7-21.
    let lines = story
        .talk("江陵府", "白坤子", &[xlqy3_shared::tr!("请白前辈吩咐")])
        .await;
    assert!(said(&lines, xlqy3_shared::tr!("隐身斗篷")), "{lines:?}");
    assert_eq!(story.var("有怨必报"), 1);
    story.give("黑鹰羽", 7).await;
    story.give("猎鹰羽", 7).await;
    let lines = story.talk("江陵府", "白坤子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("下一个是--黄雷子")),
        "{lines:?}"
    );
    assert_eq!((story.var("有怨必报"), story.log("有怨必报")), (2, 1));
    assert_eq!((story.count("黑鹰羽"), story.count("猎鹰羽")), (0, 0));

    // 黄雷子.txt:96-104 attacks; 119-124 -> 黄雷入魔的奖励.txt:7-14.
    let lines = story
        .talk(
            "江陵府",
            "黄雷子",
            &[xlqy3_shared::tr!("如果前辈不从，我只好")],
        )
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("我正有气没处撒")),
        "{lines:?}"
    );
    assert_eq!(story.var("黄雷入魔"), 1);
    story.end_fight("江陵府", "黄雷子").await;
    story.kill("黄雷子", 1).await;
    let lines = story.talk("江陵府", "黄雷子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("被一群猴崽子偷出城去了")),
        "{lines:?}"
    );
    assert_eq!((story.var("黄雷入魔"), story.log("黄雷入魔")), (2, 1));
    // 134-138 -> 17-25, then 148-153 -> 28-37.
    story.give("雷电杵", 1).await;
    let lines = story.talk("江陵府", "黄雷子", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("二十瓶二锅头")), "{lines:?}");
    assert_eq!((story.var("黄雷入魔"), story.log("黄雷入魔")), (3, 2));
    story.give("二锅头", 20).await;
    let lines = story.talk("江陵府", "黄雷子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("我就加入魔界了")),
        "{lines:?}"
    );
    assert_eq!((story.var("黄雷入魔"), story.log("黄雷入魔")), (4, 3));
    assert_eq!((story.count("雷电杵"), story.count("二锅头")), (0, 0));

    // 赤风子.txt:174-186; 白坤子.txt:193-201 and 周生.txt:11-20 -> 长舌八卦的奖励.txt:7-17.
    let lines = story
        .talk(
            "江陵府",
            "赤风子",
            &[xlqy3_shared::tr!("我这有一些江湖趣事")],
        )
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("把《宝物通典》给我找来")),
        "{lines:?}"
    );
    assert_eq!(story.var("长舌八卦"), 1);
    let lines = story.talk("江陵府", "白坤子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("混蛋周生送我的")),
        "{lines:?}"
    );
    assert_eq!((story.var("长舌八卦"), story.log("长舌八卦")), (2, 1));
    let lines = story.talk("洞庭湖", "周生", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("我来想办法吧")), "{lines:?}");
    assert_eq!((story.var("长舌八卦"), story.log("长舌八卦")), (3, 2));
    // 周生.txt:39-42 -> 19-38, then 赤风子.txt:213-217 -> 41-51.
    for (item, count) in [("金沙矿石", 10), ("翡翠", 7), ("鳄鱼皮", 2)] {
        story.give(item, count).await;
    }
    let lines = story.talk("洞庭湖", "周生", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("多谢兄台割爱")), "{lines:?}");
    assert_eq!((story.var("长舌八卦"), story.log("长舌八卦")), (4, 3));
    assert_eq!(story.count("宝物通典"), 1);
    let lines = story.talk("江陵府", "赤风子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("现在只剩下黑炎子了")),
        "{lines:?}"
    );
    assert_eq!((story.var("长舌八卦"), story.log("长舌八卦")), (5, 4));
    assert_eq!(story.count("宝物通典"), 0);

    // 黑炎子.txt:256-264.
    let lines = story
        .talk("江陵府", "黑炎子", &[xlqy3_shared::tr!("这……一言为定")])
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("白虎煞神的小舅子")),
        "{lines:?}"
    );
    assert_eq!(story.var("死债生讨"), 1);

    // 尸鬼魔人.txt:35-59 -> 死债生讨的奖励.txt:7-10, everyone attacks.
    let lines = story.talk("桐柏山", "尸鬼魔人", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("不教训你是不知好歹了")),
        "{lines:?}"
    );
    assert_eq!((story.var("死债生讨"), story.log("死债生讨")), (2, 1));
    story.end_fight("桐柏山", "尸鬼魔人").await;
    story.kill("尸鬼魔人", 1).await;
    for henchman in HENCHMEN {
        story.kill(henchman, 1).await;
    }
    // 尸鬼魔人.txt:99-110 (Sleep(30)) -> 死债生讨的奖励.txt:13-45.
    let lines = story.talk("桐柏山", "尸鬼魔人", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("起来吧，咱没仇")),
        "{lines:?}"
    );
    assert_eq!((story.var("死债生讨"), story.log("死债生讨")), (3, 2));
    assert_eq!(story.count("七宝夜光珠"), 1);

    // 黑炎子.txt:289-297 -> 死债生讨的奖励.txt:48-61.
    let before = story.purse();
    let lines = story.talk("江陵府", "黑炎子", &[]).await;

    assert!(
        said(&lines, xlqy3_shared::tr!("真有投机的眼光")),
        "{lines:?}"
    );
    assert_eq!(
        story.gained(before),
        Purse {
            exp: 240_000,
            gold: 4_500,
            numen: 4_500,
            fame: 10,
        }
    );
    assert_eq!(story.count("七宝夜光珠"), 0);
    assert_eq!((story.var("死债生讨"), story.log("死债生讨")), (4, 3));
}

/// 【魔界四将－魔】 opening pair after 死债生讨 (log 3): 五损魔君.txt:216-231
/// -> 魔海螳螂.txt, 韩闯.txt Proc A (Main line 10 is the single-`=` form
/// `If($ct=2)`, which ParseOpr maps to eEQ), then 五损魔君.txt Proc A with the
/// 羊皮卷拓本 item script (物品\羊皮卷拓本.txt:8-10 -> 羊皮.txt:3-7) and
/// 引蛇出洞.txt to 4.
#[tokio::test]
async fn demon_mantis_and_snake_lure_follow_source_scripts() {
    // Arrange
    let mut story = Story::new(
        xlqy3_shared::tr!("魔界四将驱动"),
        Seed {
            vars: &[
                ("爱财如命", 8),
                ("魔途献艺", 5),
                ("清理门户", 5),
                ("兴风作浪", 7),
                ("花露凝心", 2),
                ("有怨必报", 2),
                ("黄雷入魔", 4),
                ("长舌八卦", 5),
                ("死债生讨", 4),
            ],
            logs: &[("兴风作浪", 6), ("死债生讨", 3)],
            level: 65,
            path: AscPath::Demon,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 五损魔君.txt:222-230 -> 魔海螳螂.txt:12-15.
    let lines = story
        .talk("江陵府", "五损魔君", &[xlqy3_shared::tr!("属下已准备就绪")])
        .await;
    assert!(said(&lines, xlqy3_shared::tr!("是韩大侠")), "{lines:?}");
    assert_eq!((story.var("魔海螳螂"), story.log("魔海螳螂")), (1, 1));

    // 韩闯.txt:25-39 attacks; 41-46 -> 魔海螳螂.txt:17-32 after the kill.
    let lines = story.talk("江陵府", "韩闯", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("动手吧")), "{lines:?}");
    story.end_fight("江陵府", "韩闯").await;
    story.kill("韩闯", 1).await;
    let lines = story.talk("江陵府", "韩闯", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("是魔界的杀手")), "{lines:?}");
    assert_eq!((story.var("魔海螳螂"), story.log("魔海螳螂")), (2, 2));
    assert_eq!(
        npc_count(&*story.world.lease().await, "江陵府", "无头魔"),
        4
    );

    // 韩闯.txt:57-65 -> 魔海螳螂.txt:34-49.
    story.kill("无头魔", 4).await;
    let lines = story.talk("江陵府", "韩闯", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("韩大侠！！！")), "{lines:?}");
    assert_eq!((story.var("魔海螳螂"), story.log("魔海螳螂")), (3, 3));
    assert_eq!(npc_count(&*story.world.lease().await, "江陵府", "夜叉"), 4);

    // 韩闯.txt:75-79 -> 魔海螳螂.txt:51-61.
    story.kill("夜叉", 4).await;
    let lines = story.talk("江陵府", "韩闯", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("幸好有护心镜")), "{lines:?}");
    assert_eq!((story.var("魔海螳螂"), story.log("魔海螳螂")), (4, 4));

    // 五损魔君.txt:264-265 -> Proc A 281-296 -> 引蛇出洞.txt:3-6.
    let lines = story
        .talk(
            "江陵府",
            "五损魔君",
            &[xlqy3_shared::tr!("请魔君为属下主持公道")],
        )
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("杀！直到找出线索为止")),
        "{lines:?}"
    );
    assert_eq!((story.var("引蛇出洞"), story.log("引蛇出洞")), (1, 1));

    // 羊皮卷拓本.txt:8-10 -> 羊皮.txt:4-7 -> 引蛇出洞.txt:8-11.
    story.give("羊皮卷拓本", 1).await;
    let lines = story.use_item("羊皮卷拓本", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("线索在衡山")), "{lines:?}");
    assert_eq!((story.var("引蛇出洞"), story.log("引蛇出洞")), (2, 2));
    assert_eq!(story.count("羊皮卷拓本"), 1);

    // 五损魔君.txt:312-325 -> 引蛇出洞.txt:13-22.
    let lines = story.talk("江陵府", "五损魔君", &[]).await;
    assert!(say_any(&lines, &[xlqy3_shared::tr!("遵命")]), "{lines:?}");
    assert_eq!((story.var("引蛇出洞"), story.log("引蛇出洞")), (3, 3));
    assert_eq!(story.count("羊皮卷拓本"), 0);

    // 五损魔君.txt:350-352 -> 引蛇出洞.txt:24-53.
    for monster in ["羊角流星", "游魂", "血幽魂", "无头行尸", "石化僵尸"] {
        story.kill(monster, 10).await;
    }
    let lines = story.talk("江陵府", "五损魔君", &[]).await;

    assert!(
        said(&lines, xlqy3_shared::tr!("这一次引蛇出洞你做得很漂亮")),
        "{lines:?}"
    );
    assert_eq!((story.var("引蛇出洞"), story.log("引蛇出洞")), (4, 4));
}

fn say_any(lines: &[String], needles: &[&str]) -> bool {
    needles.iter().any(|needle| said(lines, needle))
}

/// 魔 side state once 【潇湘五丑－魔】 and 魔海螳螂 are closed; 五损魔君.txt:2-244
/// gates on every one of these.
const DEMON_AFTER_MANTIS_VARS: [(&str, i32); 11] = [
    ("曲径通幽", 1),
    ("爱财如命", 8),
    ("魔途献艺", 5),
    ("清理门户", 5),
    ("兴风作浪", 7),
    ("花露凝心", 2),
    ("有怨必报", 2),
    ("黄雷入魔", 4),
    ("长舌八卦", 5),
    ("死债生讨", 4),
    ("魔海螳螂", 4),
];

fn demon_vars(extra: &[(&'static str, i32)]) -> Vec<(&'static str, i32)> {
    DEMON_AFTER_MANTIS_VARS
        .iter()
        .copied()
        .chain(extra.iter().copied())
        .collect()
}

/// 【魔界四将－魔】 同室操戈: 五损魔君.txt Proc B 361-374 and 383-391,
/// 樵夫周.txt:13-60 and 洒扫丫鬟.txt:4-31 drive 同室操戈.txt:8-73 to 7.
#[tokio::test]
async fn demon_infighting_recovers_immortal_glyph_through_source_scripts() {
    // Arrange
    let vars = demon_vars(&[("引蛇出洞", 4)]);
    let mut story = Story::new(
        xlqy3_shared::tr!("同室操戈驱动"),
        Seed {
            vars: &vars,
            logs: &[("死债生讨", 3), ("魔海螳螂", 4), ("引蛇出洞", 4)],
            level: 65,
            path: AscPath::Demon,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 五损魔君.txt:367-373 -> 同室操戈.txt:8-11.
    let lines = story
        .talk("江陵府", "五损魔君", &[xlqy3_shared::tr!("属下遵命")])
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("樵夫周就在衡山")),
        "{lines:?}"
    );
    assert_eq!((story.var("同室操戈"), story.log("同室操戈")), (1, 1));

    // 樵夫周.txt:13-24 -> 同室操戈.txt:13-20 summons two 雷兽.
    let lines = story.talk("衡山", "樵夫周", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("关门，放狗")), "{lines:?}");
    assert_eq!((story.var("同室操戈"), story.log("同室操戈")), (2, 2));
    assert_eq!(npc_count(&*story.world.lease().await, "衡山", "雷兽"), 3);

    // 樵夫周.txt:35-40 -> 同室操戈.txt:22-29, then he attacks.
    story.kill("雷兽", 2).await;
    let lines = story.talk("衡山", "樵夫周", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("哈哈哈，哈哈哈")),
        "{lines:?}"
    );
    assert_eq!((story.var("同室操戈"), story.log("同室操戈")), (3, 3));

    // 樵夫周.txt:50-59 -> 同室操戈.txt:31-38.
    story.end_fight("衡山", "樵夫周").await;
    story.kill("樵夫周", 1).await;
    let lines = story.talk("衡山", "樵夫周", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("千万别把我交")), "{lines:?}");
    assert_eq!((story.var("同室操戈"), story.log("同室操戈")), (4, 4));

    // 洒扫丫鬟.txt:4-11 -> 同室操戈.txt:40-47 summons two 九尾狐.
    let lines = story.talk("衡山", "洒扫丫鬟", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("非礼啊")), "{lines:?}");
    assert_eq!((story.var("同室操戈"), story.log("同室操戈")), (5, 5));
    assert_eq!(npc_count(&*story.world.lease().await, "衡山", "九尾狐"), 3);

    // 洒扫丫鬟.txt:22-30 -> 同室操戈.txt:49-58 summons 寒冰尸魔.
    story.kill("九尾狐", 2).await;
    let lines = story.talk("衡山", "洒扫丫鬟", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("又是冲着仙石来的")),
        "{lines:?}"
    );
    assert_eq!((story.var("同室操戈"), story.log("同室操戈")), (6, 6));
    assert_eq!(
        npc_count(&*story.world.lease().await, "衡山", "寒冰尸魔"),
        2
    );

    // 寒冰尸魔 drops 仙字石 (seeded); 五损魔君.txt:389-391 -> 同室操戈.txt:60-73.
    story.kill("寒冰尸魔", 1).await;
    story.give("仙字石", 1).await;
    let before = story.purse();
    let lines = story.talk("江陵府", "五损魔君", &[]).await;

    assert!(said(&lines, xlqy3_shared::tr!("终于到手了")), "{lines:?}");
    assert_eq!((story.var("同室操戈"), story.log("同室操戈")), (7, 7));
    assert_eq!(story.count("仙字石"), 0);
    // 同室操戈.txt pays nothing despite line 389's promise.
    assert_eq!(story.gained(before).exp, 0);
}

/// 【魔界四将－魔】 快意恩仇: 五损魔君.txt Proc C, 黑炎子.txt:307-318, the
/// 伪装符 item script (物品\伪装符.txt:3-6 `ChangeBody(2, 30)`), 大酒坛.txt:4-28
/// (`GetBodyChange` kind 2) and 尸鬼魔人.txt:127-197 drive 快意恩仇.txt to 6.
#[tokio::test]
async fn demon_vengeance_poisons_the_feast_through_source_scripts() {
    // Arrange
    let vars = demon_vars(&[("引蛇出洞", 4), ("同室操戈", 7)]);
    let mut story = Story::new(
        xlqy3_shared::tr!("快意恩仇驱动"),
        Seed {
            vars: &vars,
            logs: &[("死债生讨", 3), ("同室操戈", 7)],
            level: 65,
            path: AscPath::Demon,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 五损魔君.txt:408-417 -> 快意恩仇.txt:4-7.
    let lines = story
        .talk("江陵府", "五损魔君", &[xlqy3_shared::tr!("属下愿单枪匹马")])
        .await;
    assert!(
        said(&lines, xlqy3_shared::tr!("我抽不出一兵一卒给你")),
        "{lines:?}"
    );
    assert_eq!((story.var("快意恩仇"), story.log("快意恩仇")), (1, 1));

    // 黑炎子.txt:308-318 -> 快意恩仇.txt:9-14.
    let lines = story.talk("江陵府", "黑炎子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("一群大象也放趴下了")),
        "{lines:?}"
    );
    assert_eq!((story.var("快意恩仇"), story.log("快意恩仇")), (2, 2));
    assert_eq!((story.count("烈性泻药"), story.count("伪装符")), (1, 1));

    // 大酒坛.txt:15-19 refuses an undisguised player.
    let lines = story.talk("桐柏山", "大酒坛", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("你还赖在这里做什么")),
        "{lines:?}"
    );
    // 伪装符.txt:3-6 disguises without consuming; 大酒坛.txt:22-28 -> 16-29.
    // A 符 is prepared for 4 ticks first (KmEquip::UseItem, Equip.cpp:653-659).
    story.use_item("伪装符", &[]).await;
    assert!(story.player.pending_item_use.is_some());
    story.finish_item_preparation().await;
    assert_eq!(story.player.cloth_appearance >> 8, 2);
    assert_eq!(story.count("伪装符"), 1);
    let lines = story.talk("桐柏山", "大酒坛", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("快去茅厕")), "{lines:?}");
    assert_eq!((story.var("快意恩仇"), story.log("快意恩仇")), (3, 3));
    assert_eq!((story.count("烈性泻药"), story.count("伪装符")), (0, 0));

    // 尸鬼魔人.txt:128-142 -> 快意恩仇.txt:31-34.
    let lines = story.talk("桐柏山", "尸鬼魔人", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("我先去茅厕")), "{lines:?}");
    assert_eq!((story.var("快意恩仇"), story.log("快意恩仇")), (4, 4));

    // 尸鬼魔人.txt:177-184 -> 快意恩仇.txt:36-65 summons 白虎煞神.
    for henchman in HENCHMEN {
        story.kill(henchman, 1).await;
    }
    let lines = story.talk("桐柏山", "尸鬼魔人", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("这点泻药算什么")),
        "{lines:?}"
    );
    assert_eq!((story.var("快意恩仇"), story.log("快意恩仇")), (5, 5));
    assert_eq!(
        npc_count(&*story.world.lease().await, "桐柏山", "白虎煞神"),
        2
    );

    // 尸鬼魔人.txt:194-197 -> 快意恩仇.txt:67-82.
    story.kill("白虎煞神", 1).await;
    let lines = story.talk("桐柏山", "尸鬼魔人", &[]).await;

    assert!(said(&lines, xlqy3_shared::tr!("元神脱壳")), "{lines:?}");
    assert_eq!((story.var("快意恩仇"), story.log("快意恩仇")), (6, 6));
}

/// 【魔界四将－魔】 一拍两散, the arc's last task: 五损魔君.txt Proc D,
/// 巫山秘道\赤魔侯.txt and 兰溪子.txt:128-139 drive 一拍两散.txt (the 熊胆
/// branch) to its reward.
#[tokio::test]
async fn demon_parting_ways_pays_arc_reward_through_source_scripts() {
    // Arrange
    let vars = demon_vars(&[("引蛇出洞", 4), ("同室操戈", 7), ("快意恩仇", 6)]);
    let mut story = Story::new(
        xlqy3_shared::tr!("一拍两散驱动"),
        Seed {
            vars: &vars,
            logs: &[("兴风作浪", 6), ("快意恩仇", 6)],
            level: 65,
            path: AscPath::Demon,
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 五损魔君.txt:437-444 -> 一拍两散.txt:8-11.
    let lines = story
        .talk(
            "江陵府",
            "五损魔君",
            &[xlqy3_shared::tr!("请魔君再给属下一个机会")],
        )
        .await;
    assert_eq!(
        (story.var("一拍两散"), story.log("一拍两散")),
        (1, 1),
        "{lines:?}"
    );

    // 赤魔侯.txt:4-16, 兰溪子.txt:129-139, 赤魔侯.txt:20-26 -> 13-27.
    let lines = story.talk("巫山秘道", "赤魔侯", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("求之不得")), "{lines:?}");
    assert_eq!((story.var("一拍两散"), story.log("一拍两散")), (2, 2));
    let lines = story.talk("江陵府", "兰溪子", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("是时候跟五损魔君翻脸了")),
        "{lines:?}"
    );
    assert_eq!((story.var("一拍两散"), story.log("一拍两散")), (3, 3));
    let lines = story.talk("巫山秘道", "赤魔侯", &[]).await;
    assert!(said(&lines, "青须寒鬼"), "{lines:?}");
    assert_eq!((story.var("一拍两散"), story.log("一拍两散")), (4, 4));

    // 赤魔侯.txt:31-41 -> 一拍两散.txt:28-36 (one 20-stack satisfies
    // `GetItem("熊胆",1,$xd)` + `If($xd<<20)`: GmFuncGetItem returns m_Num).
    story.give("熊胆", 20).await;
    let lines = story
        .talk("巫山秘道", "赤魔侯", &[xlqy3_shared::tr!("拉拢巨爪熊怪")])
        .await;
    assert!(said(&lines, xlqy3_shared::tr!("杀死石锤象")), "{lines:?}");
    assert_eq!((story.var("一拍两散"), story.log("一拍两散")), (5, 5));
    assert_eq!(story.count("熊胆"), 0);

    // 赤魔侯.txt:53-62 -> 一拍两散.txt:38-54 summons four 锤象魔.
    story.give("象魔獠牙", 15).await;
    let lines = story.talk("巫山秘道", "赤魔侯", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("只欠东风")), "{lines:?}");
    assert_eq!((story.var("一拍两散"), story.log("一拍两散")), (7, 7));
    assert_eq!(story.count("象魔獠牙"), 0);
    assert_eq!(
        npc_count(&*story.world.lease().await, "巫山秘道", "锤象魔"),
        4
    );

    // 赤魔侯.txt:87-95 -> 一拍两散.txt:56-65 summons 青须寒鬼.
    story.kill("锤象魔", 4).await;
    let lines = story.talk("巫山秘道", "赤魔侯", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("到那边你再慢慢想吧")),
        "{lines:?}"
    );
    assert_eq!((story.var("一拍两散"), story.log("一拍两散")), (9, 9));

    // 赤魔侯.txt:124-130 -> 一拍两散.txt:67-74, then he attacks.
    story.kill("青须寒鬼", 1).await;
    let lines = story.talk("巫山秘道", "赤魔侯", &[]).await;
    assert!(said(&lines, xlqy3_shared::tr!("寒冰白骨手")), "{lines:?}");
    assert_eq!((story.var("一拍两散"), story.log("一拍两散")), (10, 10));

    // 赤魔侯.txt:141-145 -> 一拍两散.txt:76-84.
    story.end_fight("巫山秘道", "赤魔侯").await;
    story.kill("赤魔侯", 1).await;
    let lines = story.talk("巫山秘道", "赤魔侯", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("今天老子放过你")),
        "{lines:?}"
    );
    assert_eq!((story.var("一拍两散"), story.log("一拍两散")), (11, 11));
    assert_eq!(story.count("五色仙石之仙"), 1);

    // 五损魔君.txt:454-469 -> 一拍两散.txt:86-97.
    let before = story.purse();
    story.talk("江陵府", "五损魔君", &[]).await;

    assert_eq!(
        story.gained(before),
        Purse {
            exp: 440_000,
            gold: 8_100,
            numen: 8_100,
            fame: 10,
        }
    );
    assert_eq!((story.var("一拍两散"), story.log("一拍两散")), (12, 12));
}

/// 【八仙】 spirit 2 (汉钟离): 断水流.txt:13-61 with 断水流的奖励.txt:9-51.
#[tokio::test]
async fn baxian_hanzhongli_spirit_follows_duanshuiliu_scripts() {
    // Arrange: 钟离后人 reached 3 through 寻找钟兴.
    let mut story = Story::new(
        xlqy3_shared::tr!("八仙汉钟离"),
        Seed {
            vars: &[
                (xlqy3_shared::tr!("八仙元神"), 1),
                (xlqy3_shared::tr!("钟离后人"), 3),
            ],
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 断水流.txt:14-20 -> 断水流的奖励.txt:9-13.
    let lines = story.talk("杭州城", "断水流", &[]).await;
    assert!(
        said(&lines, xlqy3_shared::tr!("云锦、杜木、秦墨、红烛")),
        "{lines:?}"
    );
    assert_eq!(
        (
            story.var(xlqy3_shared::tr!("钟离后人")),
            story.log("【八仙】断水流")
        ),
        (4, 1)
    );
    // 断水流.txt:46-48 -> 15-38.
    for item in ["云锦", "杜木", "秦墨", "红烛"] {
        story.give(item, 10).await;
    }
    story.talk("杭州城", "断水流", &[]).await;
    assert_eq!(
        (
            story.var(xlqy3_shared::tr!("钟离后人")),
            story.log("【八仙】断水流")
        ),
        (5, 2)
    );
    // 断水流.txt:59-61 -> 41-51.
    story.give("火剑", 1).await;
    story.talk("杭州城", "断水流", &[]).await;

    assert_eq!(
        (
            story.var(xlqy3_shared::tr!("钟离后人")),
            story.log("【八仙】断水流")
        ),
        (6, 3)
    );
    assert_eq!((story.count("火剑"), story.count("汉钟离元神")), (0, 1));
}

/// 【八仙】 spirit 3 (张果老): 奇石洞\古岩精的宝箱.txt:2-7 ->
/// 杭州城\古岩精的宝箱.txt:2-17 (`GetNpcNum` sees the placed chest).
#[tokio::test]
async fn baxian_zhangguolao_spirit_follows_chest_scripts() {
    // Arrange: the 古岩精 kill dropped 炙热的金钥匙 (seeded).
    let mut story = Story::new(
        xlqy3_shared::tr!("八仙张果老"),
        Seed {
            vars: &[(xlqy3_shared::tr!("八仙元神"), 1)],
            items: &[("炙热的金钥匙", 1)],
            ..Seed::default()
        },
    )
    .await;

    // Act
    story.talk("奇石洞", "古岩精的宝箱", &[]).await;

    // Assert
    assert_eq!(
        (
            story.var(xlqy3_shared::tr!("杀古岩精")),
            story.log("【八仙】古岩精")
        ),
        (1, 1)
    );
    assert_eq!(
        (story.count("炙热的金钥匙"), story.count("张果老元神")),
        (0, 1)
    );
}

/// 【八仙】 spirit 4 (吕洞宾): 白牡丹.txt:35-75 -> 白牡丹的奖励.txt:15-45.
#[tokio::test]
async fn baxian_lvdongbin_spirit_follows_baimudan_scripts() {
    // Arrange: 李长生 -> 白牡丹的奖励.txt:9-12 set 洞宾指剑 2.
    let mut story = Story::new(
        xlqy3_shared::tr!("八仙吕洞宾"),
        Seed {
            vars: &[
                (xlqy3_shared::tr!("八仙元神"), 1),
                (xlqy3_shared::tr!("无师自通"), 2),
                (xlqy3_shared::tr!("洞宾指剑"), 2),
            ],
            logs: &[("【八仙】洞宾指剑", 1)],
            items: &[
                ("龙蜒草", 5),
                ("鹿肉精华", 5),
                ("灵芝", 5),
                ("鸡蛋", 5),
                ("女儿红", 5),
            ],
            ..Seed::default()
        },
    )
    .await;

    // Act
    story.talk("杭州城", "白牡丹", &[]).await;

    // Assert
    assert_eq!(
        (
            story.var(xlqy3_shared::tr!("洞宾指剑")),
            story.log("【八仙】洞宾指剑")
        ),
        (3, 2)
    );
    assert_eq!(story.count("吕洞宾元神"), 1);
    for item in ["龙蜒草", "鹿肉精华", "灵芝", "鸡蛋", "女儿红"] {
        assert_eq!(story.count(item), 0, "{item} must be taken");
    }
}

/// 【八仙】 spirit 5 (何仙姑): 少林叛僧.txt:13-51 -> 少林叛僧的奖励.txt:8-23.
/// Line 19 is `GiveItem("何仙姑元神"，1)` (full-width comma): GetStr stops
/// at the quote and GetParamInt scans on to the `1` (KsScript.cpp:533-596).
#[tokio::test]
async fn baxian_hexiangu_spirit_follows_renegade_monk_scripts() {
    // Arrange
    let mut story = Story::new(
        xlqy3_shared::tr!("八仙何仙姑"),
        Seed {
            vars: &[
                (xlqy3_shared::tr!("八仙元神"), 1),
                (xlqy3_shared::tr!("无师自通"), 2),
            ],
            ..Seed::default()
        },
    )
    .await;

    // Act / Assert: 少林叛僧.txt:22-28.
    let lines = story
        .talk(
            "杭州城",
            "少林叛僧",
            &[xlqy3_shared::tr!("好的,我去找找看")],
        )
        .await;
    assert!(said(&lines, xlqy3_shared::tr!("这就对了")), "{lines:?}");
    assert_eq!(story.var("少林叛僧"), 1);
    // 少林叛僧.txt:50-51 -> 少林叛僧的奖励.txt:8-23.
    story.give("天青石", 20).await;
    story.give("上等紫檀木", 20).await;
    let lines = story.talk("杭州城", "少林叛僧", &[]).await;

    assert!(said(&lines, xlqy3_shared::tr!("东西给你了")), "{lines:?}");
    assert_eq!(
        (story.var("少林叛僧"), story.log("【八仙】贪婪的叛僧")),
        (3, 1)
    );
    assert_eq!(story.count("何仙姑元神"), 1);
    assert_eq!((story.count("天青石"), story.count("上等紫檀木")), (0, 0));
}

/// 【八仙】 spirit 6 (蓝采和): 金仆一.txt Proc B 77-92 -> 金仆一的奖励.txt:15-36
/// (line 32 is again `GiveItem("蓝采和元神"，1)`).
#[tokio::test]
async fn baxian_lancaihe_spirit_follows_jinpuyi_scripts() {
    // Arrange: 无名道士 -> 金仆一的奖励.txt:9-12 set 采和归元 2.
    let mut story = Story::new(
        xlqy3_shared::tr!("八仙蓝采和"),
        Seed {
            vars: &[
                (xlqy3_shared::tr!("八仙元神"), 1),
                (xlqy3_shared::tr!("手足情深"), 8),
                (xlqy3_shared::tr!("无师自通"), 2),
                (xlqy3_shared::tr!("采和归元"), 2),
            ],
            logs: &[("【八仙】采和归元", 1)],
            items: &[("灵符", 10), ("鸡蛋", 10), ("雄黄", 10)],
            ..Seed::default()
        },
    )
    .await;

    // Act
    let lines = story.talk("杭州城", "金仆一", &[]).await;

    // Assert
    assert!(
        said(&lines, xlqy3_shared::tr!("能取出来就送给你了")),
        "{lines:?}"
    );
    assert_eq!(
        (
            story.var(xlqy3_shared::tr!("采和归元")),
            story.log("【八仙】采和归元")
        ),
        (3, 2)
    );
    assert_eq!(story.count("蓝采和元神"), 1);
    for item in ["灵符", "鸡蛋", "雄黄"] {
        assert_eq!(story.count(item), 0, "{item} must be taken");
    }
}

/// 【八仙】 spirit 7 (韩湘子): the 被禁锢的元神 item script
/// (物品\被禁锢的元神.txt:2-12) trades 黑曜石 for the spirit.
#[tokio::test]
async fn baxian_hanxiangzi_spirit_follows_sealed_spirit_item_script() {
    // Arrange
    let mut story = Story::new(
        xlqy3_shared::tr!("八仙韩湘子"),
        Seed {
            vars: &[(xlqy3_shared::tr!("八仙元神"), 1)],
            items: &[("被禁锢的元神", 1), ("黑曜石", 1)],
            ..Seed::default()
        },
    )
    .await;

    // Act
    story.use_item("被禁锢的元神", &[]).await;

    // Assert
    assert_eq!(story.log("【八仙】杀死猪精"), 1);
    assert_eq!(
        (
            story.count("被禁锢的元神"),
            story.count("黑曜石"),
            story.count("韩湘子元神")
        ),
        (0, 0, 1)
    );
}

#[tokio::test]
async fn baxian_sealed_spirit_keeps_item_when_obsidian_is_missing_or_already_unsealed() {
    // Missing 黑曜石: must keep 被禁锢的元神 and leave task log 0.
    let mut missing = Story::new(
        xlqy3_shared::tr!("八仙缺黑曜石"),
        Seed {
            vars: &[(xlqy3_shared::tr!("八仙元神"), 1)],
            items: &[("被禁锢的元神", 1)],
            ..Seed::default()
        },
    )
    .await;
    missing.use_item("被禁锢的元神", &[]).await;
    assert_eq!(missing.log("【八仙】杀死猪精"), 0);
    assert_eq!(
        (missing.count("被禁锢的元神"), missing.count("韩湘子元神")),
        (1, 0)
    );

    // Already unsealed: must keep both 被禁锢的元神 and 黑曜石.
    let mut done = Story::new(
        xlqy3_shared::tr!("八仙已解封"),
        Seed {
            vars: &[(xlqy3_shared::tr!("八仙元神"), 1)],
            logs: &[("【八仙】杀死猪精", 1)],
            items: &[("被禁锢的元神", 1), ("黑曜石", 1)],
            ..Seed::default()
        },
    )
    .await;
    done.use_item("被禁锢的元神", &[]).await;
    assert_eq!(done.log("【八仙】杀死猪精"), 1);
    assert_eq!(
        (
            done.count("被禁锢的元神"),
            done.count("黑曜石"),
            done.count("韩湘子元神")
        ),
        (1, 1, 0)
    );
}

/// 【八仙】 spirit 8 (曹国舅): 刑部尚书.txt:65-67 -> 再找尚书.txt:9-14
/// (`GiveItem("曹国舅元神")` keeps GmFuncGiveItem's default Num = 1).
#[tokio::test]
async fn baxian_caoguojiu_spirit_follows_minister_scripts() {
    // Arrange: 赵大妈 has been helped (刑部尚书 4).
    let mut story = Story::new(
        xlqy3_shared::tr!("八仙曹国舅"),
        Seed {
            vars: &[
                (xlqy3_shared::tr!("八仙元神"), 1),
                (xlqy3_shared::tr!("无师自通"), 2),
                ("刑部尚书", 4),
            ],
            ..Seed::default()
        },
    )
    .await;

    // Act
    story.talk("杭州城", "刑部尚书", &[]).await;

    // Assert
    assert_eq!(
        (story.var("刑部尚书"), story.log("【八仙】回复尚书")),
        (5, 1)
    );
    assert_eq!(story.count("曹国舅元神"), 1);
}
