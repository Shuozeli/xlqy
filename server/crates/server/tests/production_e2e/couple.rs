//! Couples over the production WebSocket: two real sessions become a couple,
//! make ready for the wedding, marry, and play every quest that takes two,
//! from the first talk to the reward, each seen from both sides.
//!
//! The debug-only routes bring the people and the monsters next to the two;
//! every talk, kill, pickup and item use is a client command. What can be
//! bought or gathered is in the bags from the start; what only the quests
//! drop is hunted here. The favour between the two is written into the save,
//! for it takes weeks to grow.

use super::hero::Hero;
use super::support::{ProductionServer, TestWorldCredentials};
use anyhow::{anyhow, ensure, Context, Result};
use std::time::Duration;
use xlqy3_shared::models::{C2sMsg, S2cMsg, TeamControlKind};

const PASSWORD: &str = "couple-password";
const MAP: &str = "杭州城";
pub(super) const HE: &str = "情缘男";
pub(super) const SHE: &str = "情缘女";
/// The one that he marries later.
const ANOTHER: &str = "情缘新娘";
pub(super) const HE_AT: (u16, u16) = (27_341, 2_176);
pub(super) const SHE_AT: (u16, u16) = (27_213, 2_176);
const PEOPLE_AT: (u16, u16) = (27_277, 2_208);
/// The favour that a wedding wants of both.
pub(super) const FAVOR: i32 = 30_000;
/// Everybody of the couple quests and of the wedding, with the map.
const PEOPLE: [(&str, &str); 19] = [
    ("杭州城", "结缘仙子"),
    ("杭州城", "珠宝商人"),
    ("杭州城", "裁缝"),
    ("杭州城", "秀姑"),
    ("杭州城", "媒婆"),
    ("情缘岛室内", "红娘"),
    ("情缘岛室内", "情缘仙子"),
    ("杭州城", "绝情仙子"),
    ("杭州城", "杨大爷"),
    ("杭州城", "马贩"),
    ("杭州城", "小破孩"),
    ("杭州城", "孙冰剑"),
    ("杭州城", "孙冰雪"),
    ("杭州城", "苏氏"),
    ("天台山", "白发老人"),
    ("杭州城", "萧木"),
    ("杭州城", "彩霞"),
    ("杭州城", "凌源"),
    ("杭州城", "普贤大师"),
];
const DISCIPLE: (&str, &str) = ("天目山", "小牧");

fn account(name: &str) -> &'static str {
    match name {
        HE => "couple-he",
        SHE => "couple-she",
        _ => "couple-another",
    }
}

pub(super) fn character(
    name: &str,
    gender: &str,
    (x, y): (u16, u16),
    friends: &[&str],
    bag: &[(&str, u16)],
) -> serde_json::Value {
    let friends: Vec<_> = (friends.iter())
        .map(|friend| serde_json::json!({ "name": friend, "favor": FAVOR }))
        .collect();
    let bag: Vec<_> = (bag.iter().enumerate())
        .map(|(slot, (item, quantity))| {
            serde_json::json!({ "slot": slot, "item": item, "quantity": quantity })
        })
        .collect();
    serde_json::json!({
        "id": account(name),
        "password": { "kind": "test-default" },
        "characters": [{
            "id": name,
            "name": name,
            "archetype": "fresh-character",
            "profession": "taoist",
            "gender": gender,
            "level": 60,
            "attributes": {
                "strength": 10000, "celerity": 10000, "body": 10000, "soul": 100,
                "base_points": 0, "fight_points": 0, "life_skill_points": 0
            },
            "currencies": { "gold": 100_000 },
            "location": { "map": MAP, "x": x, "y": y },
            // 王大仙 has told the fortune that 结缘仙子 asks for.
            "tasks": { "variables": { "王大仙灵签": 1 } },
            "friends": friends,
            "bag": bag
        }]
    })
}

/// What the two of a wedding bring along: he for the lock, she for the knot.
pub(super) const HIS_THINGS: [(&str, u16); 7] = [
    ("并蒂莲", 11),
    ("金丝", 10),
    ("银丝", 10),
    ("上好的锦缎", 10),
    ("铂金片", 5),
    ("香料", 5),
    ("珍珠", 5),
];
pub(super) const HER_THINGS: [(&str, u16); 7] = [
    ("并蒂莲", 11),
    ("金丝", 10),
    ("银丝", 10),
    ("上好的锦缎", 10),
    ("彩绸", 5),
    ("香料", 5),
    ("金线", 5),
];
/// What 马贩 wants for the horse.
pub(super) const HORSE_DEALER: [(&str, u16); 3] = [("蜂蜜", 10), ("丹参", 5), ("桂花", 5)];

/// Changes characters that are not in the game.
pub(super) fn edit(
    server: &ProductionServer,
    name: &str,
    change: impl FnOnce(&mut serde_json::Value),
) -> Result<()> {
    let mut stored = (server.stored_player_envelope(account(name), name)?)
        .with_context(|| format!("{name} is not stored"))?;
    change(&mut stored["player"]);
    server.replace_stored_player_envelope(account(name), name, &stored)
}

/// Waits until the save of `name` holds what `wanted` looks for.
async fn saved(
    server: &ProductionServer,
    name: &str,
    what: &str,
    wanted: impl Fn(&serde_json::Value) -> bool,
) -> Result<()> {
    for _ in 0..200 {
        let stored = server.stored_player_envelope(account(name), name)?;
        if stored.is_some_and(|stored| wanted(&stored["player"])) {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Err(anyhow!("the save of {name} never held {what}"))
}

fn favor(server: &ProductionServer, name: &str) -> Result<i64> {
    let stored = server.stored_player_envelope(account(name), name)?;
    let stored = stored.with_context(|| format!("{name} is not stored"))?;
    Ok(stored["player"]["favor"].as_i64().unwrap_or(0))
}

pub(super) async fn place_people(server: &ProductionServer) -> Result<()> {
    for (map, name) in PEOPLE.into_iter().chain([DISCIPLE]) {
        server
            .debug_dialogue_showcase(map, MAP, name, PEOPLE_AT.0, PEOPLE_AT.1)
            .await
            .with_context(|| format!("place {name}"))?;
    }
    Ok(())
}

pub(super) async fn start(id: &str, accounts: Vec<serde_json::Value>) -> Result<ProductionServer> {
    let names: Vec<String> = (accounts.iter())
        .filter_map(|account| Some(account["characters"][0]["name"].as_str()?.to_owned()))
        .collect();
    let world = serde_json::json!({
        "format": "xlqy-test-world",
        "id": id,
        "random_seed": 261229,
        "clock": { "kind": "controlled", "unix_ms": 1_798_000_000_000_u64 },
        "accounts": accounts,
        "guilds": []
    });
    let server =
        ProductionServer::spawn_with_world(&world.to_string(), TestWorldCredentials::new(PASSWORD))
            .await?;
    for name in names {
        // 百花仙子 has told them which flower they were.
        edit(&server, &name, |player| player["flower"] = "牡丹".into())?;
    }
    Ok(server)
}

/// Both in one team of two, `leader` first.
async fn team(leader: &mut Hero, other: &mut Hero) -> Result<()> {
    let create = C2sMsg::TeamControl {
        kind: TeamControlKind::Create,
        target: String::new(),
        mode: 0,
    };
    let invite = C2sMsg::TeamInvite {
        target: other.name.into(),
    };
    let accept = C2sMsg::TeamAccept {
        leader: leader.name.into(),
    };
    leader.client.send(create).await?;
    leader.client.send(invite).await?;
    let invited = other
        .next(20, |message| {
            matches!(message, S2cMsg::TeamInvitation { active: true, .. })
        })
        .await;
    if let Err(error) = invited {
        leader.catch_up().await;
        return Err(error.context(format!(
            "no invitation; the leader was told {:?}",
            leader.notices
        )));
    }
    other.client.send(accept).await?;
    for hero in [leader, other] {
        together(hero).await?;
    }
    Ok(())
}

async fn together(hero: &mut Hero) -> Result<()> {
    hero.next(
        5,
        |message| matches!(message, S2cMsg::TeamUpdate { members, .. } if members.len() == 2),
    )
    .await
    .context("the team of two")?;
    Ok(())
}

/// `other` is back in the game. The team waits a minute, over a restart too;
/// after that they team up anew.
async fn meet_again(leader: &mut Hero, other: &mut Hero) -> Result<()> {
    if together(other).await.is_err() {
        team(leader, other).await?;
    }
    leader.catch_up().await;
    other.catch_up().await;
    Ok(())
}

async fn leave_team(hero: &mut Hero, other: &mut Hero) -> Result<()> {
    hero.client.send(C2sMsg::TeamLeave).await?;
    other
        .next(
            5,
            |message| matches!(message, S2cMsg::TeamUpdate { members, .. } if members.len() < 2),
        )
        .await
        .context("the team without the other one")?;
    Ok(())
}

/// Kills `monster` until `hero` has all of `wanted`.
async fn hunt(
    server: &ProductionServer,
    hero: &mut Hero,
    monster: &str,
    wanted: &[(&str, u32)],
) -> Result<()> {
    let (x, y) = if hero.name == HE { HE_AT } else { SHE_AT };
    let id = format!("entity/npc-spawn/debug-combat-showcase/{monster}/000");
    let items: Vec<&str> = wanted.iter().map(|(item, _)| *item).collect();
    for _ in 0..300 {
        if (wanted.iter()).all(|(item, count)| hero.count(item) >= *count) {
            return Ok(());
        }
        // The showcase grid starts 392 px left of its origin.
        server
            .debug_combat_showcase(MAP, monster, x + 392 + 32, y)
            .await?;
        hero.kill(&id).await?;
        hero.pick_up(&items).await?;
    }
    let held: Vec<u32> = items.iter().map(|item| hero.count(item)).collect();
    Err(anyhow!("300 {monster} left {held:?} of {wanted:?}"))
}

/// The variable of `quest` and its 任务记录.
fn stands(hero: &Hero, quest: &str) -> (i32, i32) {
    (hero.variable(quest), hero.log(quest))
}

async fn reaches(hero: &mut Hero, quest: &str, at: (i32, i32)) -> Result<()> {
    hero.settle(&format!("{quest} at {at:?}"), |hero| {
        stands(hero, quest) == at
    })
    .await
}

/// `taker` accepts `quest` from `giver`; both have it then.
async fn accept(taker: &mut Hero, other: &mut Hero, giver: &str, quest: &str) -> Result<()> {
    let lines = taker.talk(giver).await?;
    for hero in [taker, other] {
        reaches(hero, quest, (1, 1))
            .await
            .with_context(|| format!("{giver} said {lines:?}"))?;
    }
    Ok(())
}

/// `taker` hands in for both what `giver` wants for `quest`.
async fn hand_in(taker: &mut Hero, other: &mut Hero, giver: &str, quest: &str) -> Result<()> {
    let lines = taker.talk(giver).await?;
    for hero in [taker, other] {
        reaches(hero, quest, (2, 1))
            .await
            .with_context(|| format!("{giver} said {lines:?}"))?;
    }
    Ok(())
}

/// `taker` finishes `quest` with `giver`: after the hand-in each of the two
/// hears the end by himself.
async fn finish(taker: &mut Hero, other: &mut Hero, giver: &str, quest: &str) -> Result<()> {
    hand_in(taker, other, giver, quest).await?;
    for hero in [taker, other] {
        let lines = hero.talk(giver).await?;
        reaches(hero, quest, (3, 2))
            .await
            .with_context(|| format!("{giver} said {lines:?}"))?;
    }
    Ok(())
}

/// What a finished line gives to each of the two.
struct Reward {
    quest: &'static str,
    giver: &'static str,
    items: &'static [(&'static str, u32)],
    gold: u64,
    favor: i64,
}

const PLAIN_LIFE: Reward = Reward {
    quest: "感受平淡",
    giver: "杨大爷",
    items: &[("比翼双飞符", 4), ("蓝玫瑰", 5), ("黑玫瑰", 5)],
    gold: 40,
    favor: 100,
};
const PET: Reward = Reward {
    quest: "唤醒爱宠",
    giver: "小破孩",
    items: &[
        ("二生石", 1),
        ("比翼双飞符", 6),
        ("红玫瑰", 10),
        ("黑玫瑰", 5),
    ],
    gold: 60,
    favor: 100,
};
const RUNAWAYS: Reward = Reward {
    quest: "双宿双栖",
    giver: "孙冰雪",
    items: &[("比翼双飞符", 4), ("蓝玫瑰", 5), ("紫玫瑰", 5)],
    gold: 40,
    favor: 100,
};
const TREASURE: Reward = Reward {
    quest: "宝藏尽现",
    giver: "白发老人",
    items: &[("礼花", 5), ("星光灿烂", 1), ("荧光点点", 1)],
    gold: 600,
    favor: 600,
};
const SCORPION: Reward = Reward {
    quest: "斩除蝎妖",
    giver: "小牧",
    items: &[
        ("礼花", 5),
        ("爆竹", 5),
        ("心心相印", 1),
        ("鸾凤合鸣", 1),
        ("雪纷飞", 1),
    ],
    gold: 1_200,
    favor: 1_200,
};

/// One of the two hears the end of a line. `pays` is whether the reward comes.
async fn hears_the_end(
    server: &ProductionServer,
    hero: &mut Hero,
    line: &Reward,
    pays: bool,
) -> Result<()> {
    let had: Vec<u32> = line
        .items
        .iter()
        .map(|(item, _)| hero.count(item))
        .collect();
    let (gold, liked) = (hero.gold, favor(server, hero.name)?);
    let told = hero.notices.len();
    let lines = hero.talk(line.giver).await?;
    reaches(hero, line.quest, (3, 2))
        .await
        .with_context(|| format!("{} said {lines:?}", line.giver))?;
    // Nothing more comes after this.
    hero.catch_up().await;
    let got: Vec<(&str, u32)> = (line.items.iter().zip(had))
        .map(|((item, _), had)| (*item, hero.count(item).saturating_sub(had)))
        .collect();
    let expected: Vec<(&str, u32)> = (line.items.iter())
        // The stone goes on to the next quest, so everybody gets it.
        .map(|(item, count)| {
            (
                *item,
                if pays || *item == "二生石" {
                    *count
                } else {
                    0
                },
            )
        })
        .collect();
    let paid = if pays {
        (line.gold, line.favor)
    } else {
        (0, 0)
    };
    ensure!(
        got == expected && hero.gold - gold == paid.0,
        "{} got {got:?} and {} for {}",
        hero.name,
        hero.gold - gold,
        line.quest
    );
    saved(server, hero.name, "the favour of the reward", |player| {
        player["favor"].as_i64() == Some(liked + paid.1)
    })
    .await
    .with_context(|| format!("{}, from {liked}", line.quest))?;
    let once = (hero.notices[told..].iter()).any(|line| line.contains("只能领一次"));
    ensure!(once != pays, "{}: {:?}", hero.name, &hero.notices[told..]);
    Ok(())
}

/// The last quest of a line, `taker` first.
async fn both_hear_the_end(
    server: &ProductionServer,
    (taker, first): (&mut Hero, bool),
    (other, second): (&mut Hero, bool),
    line: &Reward,
) -> Result<()> {
    hand_in(taker, other, line.giver, line.quest).await?;
    hears_the_end(server, taker, line, first).await?;
    hears_the_end(server, other, line, second).await
}

/// Both answer 结缘仙子, and the next talk makes them a couple.
async fn become_a_couple(server: &ProductionServer, he: &mut Hero, she: &mut Hero) -> Result<()> {
    let yes = ["3.", "是的，我愿意"];
    let flowers = [he.count("并蒂莲"), she.count("并蒂莲")];
    let asked = he.talk_choosing("结缘仙子", &yes).await?;
    ensure!(asked.contains(&format!("『{}』", she.name)), "{asked}");
    hears(she, &format!("『{}』愿意和您结为情侣", he.name)).await?;
    let asked = she.talk_choosing("结缘仙子", &yes).await?;
    ensure!(asked.contains(&format!("『{}』", he.name)), "{asked}");
    hears(he, "你们两位都答应结为情侣了").await?;
    he.talk_choosing("结缘仙子", &yes[..1]).await?;
    for (hero, had) in [&mut *he, &mut *she].into_iter().zip(flowers) {
        hero.settle("11 并蒂莲 less", |hero| hero.count("并蒂莲") + 11 == had)
            .await?;
    }
    for (name, partner) in [(he.name, she.name), (she.name, he.name)] {
        saved(server, name, "the partner", |player| {
            player["partner"] == partner && player["married"] == false
        })
        .await?;
    }
    Ok(())
}

async fn hears(hero: &mut Hero, line: &str) -> Result<()> {
    hero.settle(line, |hero| {
        (hero.notices.iter()).any(|notice| notice.contains(line))
    })
    .await
}

/// Months pass: both leave, their favour grows, the server starts anew, and
/// they meet again.
async fn grow_fond(
    server: ProductionServer,
    he: Hero,
    she: Hero,
) -> Result<(ProductionServer, Hero, Hero)> {
    let names = [he.name, she.name];
    drop((he, she));
    // The logouts have ended.
    tokio::time::sleep(Duration::from_secs(3)).await;
    for name in names {
        edit(&server, name, |player| player["favor"] = FAVOR.into())?;
    }
    let server = server.restart().await?;
    place_people(&server).await?;
    let mut he = Hero::login(&server, names[0]).await?;
    let mut she = Hero::login(&server, names[1]).await?;
    meet_again(&mut he, &mut she).await?;
    Ok((server, he, she))
}

/// Ring, dress, and lock or knot, everything paid.
async fn make_ready(hero: &mut Hero, dress: &str, token: &str) -> Result<()> {
    let gold = hero.gold;
    hero.talk_choosing("珠宝商人", &["是的我需要订做"]).await?;
    hero.settle("the order of the ring", |hero| {
        hero.variable("结婚戒指") == 1 && hero.gold + 1_000 == gold
    })
    .await?;
    let told = hero.talk_choosing("裁缝", &["订做结婚礼服"]).await?;
    for material in ["金丝", "银丝", "上好的锦缎"] {
        ensure!(told.contains(material), "{told}");
    }
    hero.settle("the order of the dress", |hero| {
        hero.variable("结婚礼服") == 1
    })
    .await?;
    hero.talk_choosing("裁缝", &[dress]).await?;
    hero.settle(dress, |hero| {
        hero.variable("结婚礼服") == 2
            && hero.count(dress) == 1
            && hero.count("金丝") == 0
            && hero.gold + 2_000 == gold
    })
    .await?;
    tie(hero, token).await
}

/// The 同心锁 or 同心结 of 秀姑.
async fn tie(hero: &mut Hero, token: &str) -> Result<()> {
    hero.talk_choosing("秀姑", &["是的"]).await?;
    hero.settle("the promise to 秀姑", |hero| {
        hero.variable("同心同锁") == 1
    })
    .await?;
    hero.talk("秀姑").await?;
    hero.settle(token, |hero| {
        hero.variable("同心同锁") == 2 && hero.count(token) == 1
    })
    .await
}

/// 红娘 invites everybody, once a day.
async fn invite(he: &mut Hero, she: &mut Hero) -> Result<()> {
    let gold = he.gold;
    for _ in 0..2 {
        // The first talk only looks whether both are ready.
        he.talk_choosing("红娘", &["1."]).await?;
        he.catch_up().await;
        if he.gold != gold {
            break;
        }
    }
    ensure!(he.gold + 10_000 == gold, "{} of {gold} left", he.gold);
    she.settle("an invitation", |she| she.count("菊之柬") == 1)
        .await?;
    let gold = he.gold;
    he.talk_choosing("红娘", &["1."]).await?;
    he.catch_up().await;
    she.catch_up().await;
    ensure!(
        he.gold == gold && she.count("菊之柬") == 1,
        "invited twice in a day: {} of {gold}, {:?}",
        he.gold,
        he.notices
    );
    Ok(())
}

/// Both say yes to 情缘仙子, he leads through the ceremony, she marries them.
async fn wed(server: &ProductionServer, he: &mut Hero, she: &mut Hero) -> Result<()> {
    let yes = ["1）", "1、是的"];
    let asked = he.talk_choosing("情缘仙子", &yes).await?;
    ensure!(
        asked.contains(&format!("和『{}』结婚", she.name)),
        "{asked}"
    );
    hears(she, &format!("『{}』愿意和您结婚", he.name)).await?;
    let asked = she.talk_choosing("情缘仙子", &yes).await?;
    ensure!(asked.contains(&format!("和『{}』结婚", he.name)), "{asked}");
    hears(he, "你们两位都答应结婚了").await?;
    he.talk_choosing("情缘仙子", &yes[..1]).await?;
    for item in ["拜天地", "拜恩师", "夫妻对拜", "礼成"] {
        he.settle(item, |he| he.count(item) == 1).await?;
        // The fireworks of the step before go on for a while.
        for _ in 0..40 {
            he.use_item(item).await?;
            he.catch_up().await;
            if he.count(item) == 0 {
                break;
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        ensure!(
            he.count(item) == 0,
            "{item} is not used: {}",
            he.last_action
        );
    }
    let mut told = String::new();
    for _ in 0..40 {
        told = he.talk_choosing("情缘仙子", &yes[..1]).await?;
        if told.contains("祝贺二位喜结良缘") {
            break;
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
    ensure!(told.contains("祝贺二位喜结良缘"), "{told}");
    for (name, partner) in [(he.name, she.name), (she.name, he.name)] {
        saved(server, name, "the marriage", |player| {
            player["partner"] == partner && player["married"] == true
        })
        .await?;
    }
    for (hero, ring, token) in [(he, "君子", "同心锁"), (she, "淑女", "同心结")] {
        hero.settle("one ring for ever, and the token gone", |hero| {
            hero.count(ring) == 1 && hero.count(token) == 0
        })
        .await?;
    }
    Ok(())
}

/// 感受平淡 up to the horse, with 马贩之忧 on the way.
async fn find_the_horse(taker: &mut Hero, other: &mut Hero) -> Result<()> {
    accept(taker, other, "杨大爷", "感受平淡").await?;
    accept(taker, other, "马贩", "马贩之忧").await?;
    finish(taker, other, "马贩", "马贩之忧").await?;
    // Whoever did not hand it in keeps the horse of the first time.
    for hero in [taker, other] {
        hero.settle("步景", |hero| hero.count("步景") >= 1).await?;
    }
    Ok(())
}

/// 缘起八戒, 天台夺符, 唤醒爱宠.
async fn wake_the_pet(server: &ProductionServer, taker: &mut Hero, other: &mut Hero) -> Result<()> {
    accept(taker, other, "小破孩", "缘起八戒").await?;
    hunt(server, taker, "猪八戒", &[("猪八戒的牙", 1)]).await?;
    finish(taker, other, "小破孩", "缘起八戒").await?;
    accept(taker, other, "小破孩", "天台夺符").await?;
    hunt(server, taker, "毒蜂", &[("召唤符", 1)]).await?;
    finish(taker, other, "小破孩", "天台夺符").await?;
    accept(taker, other, "小破孩", "唤醒爱宠").await?;
    hunt(server, taker, "蜜蜂", &[("蓝色矿石", 10)]).await?;
    both_hear_the_end(server, (taker, true), (other, true), &PET).await
}

/// 兄妹反目, 双宿双栖.
async fn help_the_runaways(
    server: &ProductionServer,
    taker: &mut Hero,
    other: &mut Hero,
) -> Result<()> {
    accept(taker, other, "孙冰剑", "兄妹反目").await?;
    finish(taker, other, "孙冰雪", "兄妹反目").await?;
    accept(taker, other, "孙冰雪", "双宿双栖").await?;
    hunt(server, taker, "毒蜂", &[("疾风符", 6)]).await?;
    hunt(server, taker, "疯羊", &[("五雷护身符", 6)]).await?;
    both_hear_the_end(server, (taker, true), (other, true), &RUNAWAYS).await
}

/// 梦之所托, 鸳鸯二箭, 宝藏尽现. The other one leaves the team on the way.
async fn find_the_treasure(
    server: &ProductionServer,
    taker: &mut Hero,
    other: &mut Hero,
) -> Result<()> {
    accept(taker, other, "苏氏", "梦之所托").await?;
    hunt(server, taker, "狩猎毒蜂王", &[("幻仙紫叶", 1)]).await?;
    finish(taker, other, "白发老人", "梦之所托").await?;
    accept(taker, other, "白发老人", "鸳鸯二箭").await?;
    leave_team(other, taker).await?;
    hunt(server, taker, "蝙蝠", &[("鸳箭", 10), ("鸯箭", 10)]).await?;
    comes_alone(taker, "白发老人", "鸳鸯二箭").await?;
    team(taker, other).await?;
    finish(taker, other, "白发老人", "鸳鸯二箭").await?;
    accept(taker, other, "白发老人", "宝藏尽现").await?;
    hunt(server, taker, "青翼蝠王", &[("金池玉匙", 1)]).await?;
    both_hear_the_end(server, (taker, true), (other, true), &TREASURE).await
}

/// Whoever comes alone hears why nothing goes on, and loses nothing.
async fn comes_alone(hero: &mut Hero, giver: &str, quest: &str) -> Result<()> {
    let told = hero.notices.len();
    let lines = hero.talk(giver).await?;
    hero.catch_up().await;
    let told = &hero.notices[told..];
    ensure!(
        told.iter().any(|line| line.contains("双人任务")),
        "{giver} said {lines:?}, and {told:?}"
    );
    ensure!(stands(hero, quest) == (1, 1), "{:?}", stands(hero, quest));
    Ok(())
}

/// 一往情深 to 斩除蝎妖. The connection of the other one breaks on the way.
async fn save_the_scholar(
    server: &ProductionServer,
    taker: &mut Hero,
    mut other: Hero,
) -> Result<Hero> {
    accept(taker, &mut other, "萧木", "一往情深").await?;
    finish(taker, &mut other, "萧木", "一往情深").await?;
    accept(taker, &mut other, "萧木", "爱意绵绵").await?;
    finish(taker, &mut other, "彩霞", "爱意绵绵").await?;
    accept(taker, &mut other, "彩霞", "事之缘由").await?;
    finish(taker, &mut other, "凌源", "事之缘由").await?;
    accept(taker, &mut other, "普贤大师", "聚魂灵丹").await?;
    let name = other.name;
    drop(other);
    hunt(server, taker, "黑寡妇", &[("聚魂丹", 3), ("冰凝滴露", 5)]).await?;
    comes_alone(taker, "普贤大师", "聚魂灵丹").await?;
    let mut other = Hero::login(server, name).await?;
    meet_again(taker, &mut other).await?;
    reaches(&mut other, "聚魂灵丹", (1, 1)).await?;
    finish(taker, &mut other, "普贤大师", "聚魂灵丹").await?;
    accept(taker, &mut other, "小牧", "转危为安").await?;
    finish(taker, &mut other, "小牧", "转危为安").await?;
    accept(taker, &mut other, "小牧", "斩除蝎妖").await?;
    hunt(server, taker, "蝎子王", &[("重玄晶", 1)]).await?;
    both_hear_the_end(server, (taker, true), (&mut other, true), &SCORPION).await?;
    Ok(other)
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn two_become_a_couple_marry_and_play_every_quest_of_a_couple() -> Result<()> {
    // Arrange
    let roses = [
        ("红玫瑰", 25),
        ("白玫瑰", 15),
        ("蓝玫瑰", 25),
        ("黑玫瑰", 9),
        ("紫玫瑰", 25),
        ("灵符", 5),
    ];
    let his = [&HIS_THINGS[..], &HORSE_DEALER, &roses].concat();
    let hers = [&HER_THINGS[..], &[("灯芯草", 10), ("孔雀石", 10)]].concat();
    let world = vec![
        character(HE, "male", HE_AT, &[SHE], &his),
        character(SHE, "female", SHE_AT, &[HE], &hers),
    ];
    let server = start("couple/whole-way", world).await?;
    place_people(&server).await?;
    let mut he = Hero::login(&server, HE).await?;
    let mut she = Hero::login(&server, SHE).await?;
    team(&mut he, &mut she).await?;

    // Act + Assert: first as lovers.
    become_a_couple(&server, &mut he, &mut she).await?;
    find_the_horse(&mut he, &mut she).await?;
    both_hear_the_end(&server, (&mut he, true), (&mut she, true), &PLAIN_LIFE).await?;

    // The wedding.
    let (server, mut he, mut she) = grow_fond(server, he, she).await?;
    make_ready(&mut he, "佳偶天成", "同心锁").await?;
    make_ready(&mut she, "珠联璧合", "同心结").await?;
    invite(&mut he, &mut she).await?;
    wed(&server, &mut he, &mut she).await?;

    // The others as a married couple, by turns.
    wake_the_pet(&server, &mut she, &mut he).await?;
    help_the_runaways(&server, &mut he, &mut she).await?;
    find_the_treasure(&server, &mut she, &mut he).await?;
    let mut she = save_the_scholar(&server, &mut he, she).await?;

    // Nobody pays a second time.
    for hero in [&mut he, &mut she] {
        let gold = hero.gold;
        for line in [PLAIN_LIFE, PET, RUNAWAYS, TREASURE, SCORPION] {
            hero.talk(line.giver).await?;
            hero.catch_up().await;
            ensure!(hero.gold == gold, "{} paid {} again", line.giver, hero.name);
        }
    }
    server.shutdown().await
}

#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn who_divorces_and_marries_again_is_not_paid_twice() -> Result<()> {
    // Arrange: he has done a line with his first wife, and his ring.
    let twice = [
        ("并蒂莲", 11),
        ("铂金片", 5),
        ("香料", 5),
        ("珍珠", 5),
        ("绝情丹", 11),
    ];
    let his = [&HIS_THINGS[..], &HORSE_DEALER, &HORSE_DEALER, &twice].concat();
    let world = vec![
        character(HE, "male", HE_AT, &[SHE, ANOTHER], &his),
        character(SHE, "female", SHE_AT, &[HE], &HER_THINGS),
        character(ANOTHER, "female", SHE_AT, &[HE], &HER_THINGS),
    ];
    let server = start("couple/second-marriage", world).await?;
    place_people(&server).await?;
    let mut he = Hero::login(&server, HE).await?;
    let mut she = Hero::login(&server, SHE).await?;
    team(&mut he, &mut she).await?;
    become_a_couple(&server, &mut he, &mut she).await?;
    let (server, mut he, mut she) = grow_fond(server, he, she).await?;
    make_ready(&mut he, "佳偶天成", "同心锁").await?;
    make_ready(&mut she, "珠联璧合", "同心结").await?;
    wed(&server, &mut he, &mut she).await?;
    find_the_horse(&mut he, &mut she).await?;
    both_hear_the_end(&server, (&mut he, true), (&mut she, true), &PLAIN_LIFE).await?;

    // Act: the divorce, and the second wife.
    let told = he.talk_choosing("绝情仙子", &["2.", "1."]).await?;
    ensure!(told.contains("好感归零"), "{told}");
    for name in [HE, SHE] {
        saved(&server, name, "the divorce", |player| {
            player["partner"] == "" && player["married"] == false && player["favor"] == 0
        })
        .await?;
    }
    leave_team(&mut she, &mut he).await?;
    let mut another = Hero::login(&server, ANOTHER).await?;
    team(&mut he, &mut another).await?;
    become_a_couple(&server, &mut he, &mut another).await?;
    let (server, mut he, mut another) = grow_fond(server, he, another).await?;
    let gold = he.gold;
    // Ring and dress he has; the lock is made for every wedding.
    he.talk_choosing("媒婆", &["2."]).await?;
    tie(&mut he, "同心锁").await?;
    make_ready(&mut another, "珠联璧合", "同心结").await?;
    wed(&server, &mut he, &mut another).await?;
    ensure!(he.gold == gold, "he paid for a second ring");
    find_the_horse(&mut he, &mut another).await?;

    // Assert: only she, for whom it is the first time, is paid.
    both_hear_the_end(&server, (&mut he, false), (&mut another, true), &PLAIN_LIFE).await?;
    server.shutdown().await
}

/// Both have done the line before, and do it again after a divorce.
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn the_same_two_marry_again_and_play_a_line_again() -> Result<()> {
    // Arrange
    let twice = [("并蒂莲", 11), ("绝情丹", 11)];
    let his = [&HIS_THINGS[..], &HORSE_DEALER, &HORSE_DEALER, &twice].concat();
    let hers = [&HER_THINGS[..], &twice[..1]].concat();
    let world = vec![
        character(HE, "male", HE_AT, &[SHE], &his),
        character(SHE, "female", SHE_AT, &[HE], &hers),
    ];
    let server = start("couple/the-same-two", world).await?;
    place_people(&server).await?;
    let mut he = Hero::login(&server, HE).await?;
    let mut she = Hero::login(&server, SHE).await?;
    team(&mut he, &mut she).await?;
    become_a_couple(&server, &mut he, &mut she).await?;
    find_the_horse(&mut he, &mut she).await?;
    both_hear_the_end(&server, (&mut he, true), (&mut she, true), &PLAIN_LIFE).await?;
    let (server, mut he, mut she) = grow_fond(server, he, she).await?;
    make_ready(&mut he, "佳偶天成", "同心锁").await?;
    make_ready(&mut she, "珠联璧合", "同心结").await?;
    wed(&server, &mut he, &mut she).await?;
    he.talk_choosing("绝情仙子", &["2.", "1."]).await?;
    saved(&server, SHE, "the divorce", |player| {
        player["partner"] == ""
    })
    .await?;

    // Act
    become_a_couple(&server, &mut he, &mut she).await?;
    find_the_horse(&mut he, &mut she).await?;

    // Assert
    both_hear_the_end(&server, (&mut he, false), (&mut she, false), &PLAIN_LIFE).await?;
    server.shutdown().await
}

fn already_married(server: &ProductionServer) -> Result<()> {
    for (name, partner) in [(HE, SHE), (SHE, HE)] {
        edit(server, name, |player| {
            player["partner"] = partner.into();
            player["married"] = true.into();
            player["favor"] = FAVOR.into();
        })?;
    }
    Ok(())
}

/// The first of each line sent every married couple away.
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn a_married_couple_is_welcome_at_every_giver() -> Result<()> {
    // Arrange
    let world = vec![
        character(HE, "male", HE_AT, &[SHE], &[]),
        character(SHE, "female", SHE_AT, &[HE], &[]),
    ];
    let server = start("couple/married", world).await?;
    already_married(&server)?;
    place_people(&server).await?;
    let mut he = Hero::login(&server, HE).await?;
    let mut she = Hero::login(&server, SHE).await?;
    team(&mut he, &mut she).await?;

    // Act
    let mut sent_away = Vec::new();
    for (giver, quest) in [
        ("杨大爷", "感受平淡"),
        ("小破孩", "缘起八戒"),
        ("孙冰剑", "兄妹反目"),
        ("苏氏", "梦之所托"),
        ("萧木", "一往情深"),
    ] {
        let lines = he.talk(giver).await?;
        he.catch_up().await;
        she.catch_up().await;
        let both = [stands(&he, quest), stands(&she, quest)];
        if both != [(1, 1); 2] {
            sent_away.push(format!("{giver}: {lines} {both:?}"));
        }
    }

    // Assert
    ensure!(sent_away.is_empty(), "sent away: {sent_away:#?}");
    server.shutdown().await
}

/// She stayed married to him, and had to come and pay for a divorce as well.
#[tokio::test]
#[ignore = "starts a real production server on a throwaway SQLite save"]
async fn who_is_left_while_away_is_alone_at_the_next_login() -> Result<()> {
    // Arrange
    let world = vec![
        character(HE, "male", HE_AT, &[SHE], &[("绝情丹", 11)]),
        character(SHE, "female", SHE_AT, &[HE], &[]),
    ];
    let server = start("couple/left", world).await?;
    already_married(&server)?;
    place_people(&server).await?;
    let alone = |player: &serde_json::Value| {
        player["partner"] == "" && player["married"] == false && player["favor"] == 0
    };
    let mut he = Hero::login(&server, HE).await?;
    he.talk_choosing("绝情仙子", &["2.", "1."]).await?;
    saved(&server, HE, "the divorce", alone).await?;

    // Act
    let mut she = Hero::login(&server, SHE).await?;

    // Assert
    hears(&mut she, &format!("『{HE}』已经和你解除了关系")).await?;
    drop(she);
    saved(&server, SHE, "the divorce", alone).await?;
    server.shutdown().await
}
