//! 技能/物品 action 往返：Cast / UpgradeSkill / UseItem 发 ServerAction，
//! FakeBackend 应用(升级/施法扣蓝冷却/消耗)，回写快照 → ViewState 反映结果。
mod common;
use common::sim;
use xlqy_core::{Sim, SkillState};

fn skill<'a>(s: &'a Sim, name: &str) -> xlqy_core::SkillView {
    s.view()
        .skill
        .unwrap()
        .skills
        .into_iter()
        .find(|k| k.name == name)
        .unwrap()
}

#[test]
fn upgrade_learned_skill_raises_level_and_spends_points() {
    let mut s = sim();
    s.dispatch("open:Skill");
    s.dispatch("skillpage:2");
    let before = skill(&s, "索命一剑");
    assert_eq!(before.level, 1);
    assert!(before.can_advance);
    let cost = before.next_cost; // 6
    let pts0 = s.view().skill.unwrap().fight_pts; // 9

    s.dispatch("upskill:dao/jian/suoming");
    assert_eq!(s.verbs_sent(), vec!["upskill"]);

    let after = skill(&s, "索命一剑");
    assert_eq!(after.level, 2, "等级 1→2");
    assert_eq!(
        s.view().skill.unwrap().fight_pts,
        pts0 - cost,
        "战斗点扣除升级消耗"
    );
}

#[test]
fn upgrade_unlearned_skill_learns_it_at_level_one() {
    let mut s = sim();
    // 困仙咒 未学 (fixture 里无 entry)。为让其可学，先把角色练到够等级/够点:
    // 直接学习动作仍会消耗点数 — 这里只验证「学会 = 出现 entry 且 level 1」。
    s.dispatch("open:Skill");
    s.dispatch("skillpage:0");
    assert_eq!(skill(&s, "困仙咒").state, SkillState::Unlearned);

    s.dispatch("upskill:dao/zhou/kunxian");
    assert_eq!(s.verbs_sent(), vec!["upskill"]);

    let k = skill(&s, "困仙咒");
    assert!(k.learned, "已学");
    assert_eq!(k.level, 1);
    assert_ne!(k.state, SkillState::Unlearned);
}

#[test]
fn cast_spends_mana_and_sets_cooldown() {
    let mut s = sim();
    s.dispatch("open:Character");
    s.dispatch("open:Skill");
    s.dispatch("skillpage:1");
    let qk = skill(&s, "乾坤符"); // L3, cast_mana 20
    assert_eq!(qk.cast_mana, 20);
    let mana0 = s.view().character.unwrap().mana[0]; // 460

    s.dispatch("cast:dao/fu/qiankun");
    assert_eq!(s.verbs_sent(), vec!["cast"]);

    assert_eq!(s.view().character.unwrap().mana[0], mana0 - 20, "施法扣蓝");
    assert_eq!(skill(&s, "乾坤符").cooldown, 50, "进入冷却");
}

#[test]
fn use_item_consumes_one_from_the_stack() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    let before = s.view().inventory.unwrap().bag[5].item.clone().unwrap();
    assert_eq!((before.name.as_str(), before.qty), ("回城符", 5));

    s.dispatch("use:Bag:5");
    assert_eq!(s.verbs_sent(), vec!["use"]);

    let after = s.view().inventory.unwrap().bag[5].item.clone().unwrap();
    assert_eq!(after.qty, 4, "堆叠 5→4");
}

#[test]
fn using_last_of_a_stack_empties_the_slot() {
    let mut s = sim();
    s.dispatch("open:Inventory");
    // 暗龙冠 qty 1 @ Bag:1 — 使用一次即清空 (fake backend 不校验装备, 仅演示消耗)
    s.dispatch("use:Bag:1");
    assert!(
        s.view().inventory.unwrap().bag[1].item.is_none(),
        "用光 → 空格"
    );
}
