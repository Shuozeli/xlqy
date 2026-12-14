use super::*;
use crate::ui::ServerAction;

const SHOWN: Shown = Shown { show_life: true };

/// The editor action behind one setting command.
fn one(path: &str, value: i32) -> ServerAction {
    let mut events = set_event(path, value, &SHOWN).expect("known setting");
    assert_eq!(events.len(), 1, "{path}");
    let mut actions = ui::reduce(&mut ui::UiModel::default(), events.remove(0));
    assert_eq!(actions.len(), 1, "{path}");
    actions.remove(0)
}

fn cmd(arg: &str) -> MobileCmd {
    MobileCmd {
        verb: "assistant_set".into(),
        arg: arg.into(),
        a: 1,
        b: 0,
    }
}

#[test]
fn every_rule_can_be_switched_off_and_changed() {
    use medicine::Edit as Med;
    use protection::Edit as Prot;
    // Arrange
    let sit = |edit| ServerAction::AssistantProtection(edit);
    let med = |edit| ServerAction::AssistantMedicine(edit);
    // Act + Assert
    for (path, value, expected) in [
        ("meditation.enabled", 0, sit(Prot::MeditationMaster(false))),
        (
            "meditation.life.enabled",
            0,
            sit(Prot::MeditationEnabled(protection::Resource::Life, false)),
        ),
        (
            "meditation.pet.threshold",
            35,
            sit(Prot::MeditationThreshold(protection::Resource::PetLife, 35)),
        ),
        ("medicine.enabled", 0, med(Med::Master(false))),
        (
            "medicine.thew.enabled",
            1,
            med(Med::Enabled(medicine::Resource::Thew, true)),
        ),
        (
            "medicine.mana.interval",
            9,
            med(Med::Interval(medicine::Resource::Mana, 9)),
        ),
        ("efficiency.enabled", 0, sit(Prot::EfficiencyEnabled(false))),
        ("efficiency.interval", 120, sit(Prot::EfficiencyInterval(120))),
        (
            "escape.gold",
            0,
            sit(Prot::EscapeColor(protection::Color::Gold, false)),
        ),
        (
            "basic.capture",
            1,
            ServerAction::AssistantBasic(basic::Edit::AutoCapture(true)),
        ),
        (
            "chat.channel",
            3,
            ServerAction::AssistantChat(chat::Edit::Channel(3)),
        ),
    ] {
        assert_eq!(one(path, value), expected, "{path}");
    }
}

#[test]
fn choosing_a_medicine_does_not_switch_the_medicine_master_on() {
    // Act
    let event = one("medicine.life.item=金创药", 0);
    // Assert
    assert_eq!(
        event,
        ServerAction::AssistantMedicine(medicine::Edit::ItemName(
            medicine::Resource::Life,
            "金创药".into()
        ))
    );
}

#[test]
fn skill_rows_take_a_key_and_an_interval() {
    // Act
    let key = one("skill.support.2.key", 9);
    let interval = one("skill.attack.5.interval", 7);
    // Assert
    assert_eq!(
        key,
        ServerAction::AssistantSkill(AssistantSkillEdit::Select {
            support: true,
            index: 2,
            key: AssistantQuickSlot::from_index(9).unwrap(),
        })
    );
    assert_eq!(
        interval,
        ServerAction::AssistantSkill(AssistantSkillEdit::Interval {
            support: false,
            index: 5,
            seconds: 7,
        })
    );
}

#[test]
fn unknown_or_out_of_range_settings_are_ignored() {
    for path in [
        "",
        "meditation.soul.enabled",
        "skill.attack.6.enabled",
        "skill.support.4.key",
        "filter.skin.enabled",
        "chat.colour",
    ] {
        assert!(set_event(path, 1, &SHOWN).is_none(), "{path}");
    }
    assert!(set_event("skill.attack.0.key", 10, &SHOWN).is_none());
}

#[test]
fn typed_lines_lose_blanks_repeats_and_emoji() {
    // Act
    let event = one("filter.combat.lines= 山鸡 \n\n山鸡\n赤血蝶😀\n", 0);
    // Assert
    assert_eq!(
        event,
        ServerAction::AssistantFilters(filters::Command::Edit(filters::Edit::Lines(
            filters::Kind::Combat,
            "山鸡\n赤血蝶".into()
        )))
    );
}

#[test]
fn life_numbers_toggle_only_when_the_shown_value_differs() {
    // Arrange
    let mut model = ui::UiModel::default();
    let shown = |m: &ui::UiModel| Shown {
        show_life: xlqy_core::assistant::project_assistant(&m.assistant).show_life,
    };
    let before = shown(&model).show_life;
    // Act: the same command twice, as after a held-back edit.
    for _ in 0..2 {
        for event in set_event("show_life", i32::from(!before), &shown(&model)).unwrap() {
            ui::reduce(&mut model, event);
        }
    }
    // Assert
    assert_eq!(shown(&model).show_life, !before);
}

#[test]
fn autosave_waits_for_the_last_edit_and_fires_once() {
    // Arrange
    let mut save = AutoSave::default();
    save.edited(1_000);
    save.edited(1_400);
    // Act
    let fired: Vec<bool> = [1_600, 1_999, 2_000, 2_001]
        .into_iter()
        .map(|now| save.take_due(now, false))
        .collect();
    // Assert
    assert_eq!(fired, [false, false, true, false]);
}

#[test]
fn edits_during_a_save_are_replayed_in_order_after_it() {
    // Arrange
    let mut save = AutoSave::default();
    assert!(save.hold_if_saving(&cmd("mount"), true));
    assert!(save.hold_if_saving(&cmd("escape.enabled"), true));
    // Act
    let during = save.release(true, false);
    let after = save.release(false, false);
    // Assert
    assert!(during.is_empty());
    let paths: Vec<_> = after.iter().map(|c| c.arg.as_str()).collect();
    assert_eq!(paths, ["mount", "escape.enabled"]);
    assert!(save.release(false, false).is_empty());
}

#[test]
fn a_conflict_drops_held_edits() {
    // Arrange
    let mut save = AutoSave::default();
    save.hold_if_saving(&cmd("mount"), true);
    // Act
    let after = save.release(false, true);
    // Assert
    assert!(after.is_empty());
}

#[test]
fn nearby_names_fit_each_filter() {
    // Arrange
    let entity = |name: &str, kind: &str, interaction| ui::Entity {
        name: name.into(),
        kind: kind.into(),
        interaction,
        ..Default::default()
    };
    let mut pet = entity("小狐狸", "enemy", ui::EntityInteraction::PassiveAttack);
    pet.owner_name = "甲".into();
    let world = ui::WorldSnapshot {
        entities: vec![
            entity("山鸡", "enemy", ui::EntityInteraction::PassiveAttack),
            entity("山鸡", "enemy", ui::EntityInteraction::PassiveAttack),
            entity("游侠", "player", ui::EntityInteraction::PassiveAttack),
            entity("当归", "task", ui::EntityInteraction::Gather),
            entity("铁矿", "task", ui::EntityInteraction::Dig),
            entity("草药", "item", ui::EntityInteraction::Item),
            pet,
        ],
        ..Default::default()
    };
    // Act
    let names = filters::Kind::ALL.map(|kind| nearby_names(&world, kind));
    // Assert
    assert_eq!(names, [vec!["草药"], vec!["山鸡"], vec!["当归"], vec!["铁矿"]]);
}

#[test]
fn a_monster_grade_switch_names_the_wire_grade() {
    // Arrange / Act
    let blue = set_event("filter.grade.3", 0, &SHOWN);
    let unknown = set_event("filter.grade.x", 0, &SHOWN);
    // Assert
    let events = blue.expect("known path");
    assert!(matches!(
        events.as_slice(),
        [ui::UiEvent::AssistantFilters(filters::Command::Edit(
            filters::Edit::AttackGrade(3, false)
        ))]
    ));
    assert!(unknown.is_none());
}
