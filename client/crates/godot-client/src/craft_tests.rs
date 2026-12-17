//! 工坊 on the phone: what a button of the .gd page sends to the server.

use xlqy_core::dispatch_with_world;
use xlqy_core::equipment_inlay::{EquipmentInlayRequest, EquipmentInlaySnapshot};

use crate::craft_projection::{project_craft, project_tools};
use crate::craft_sheet::CraftSheet;
use crate::mobile_bridge::commands::{execute_commands, MobileCmd, MobileRuntimeState};
use crate::ui::{self, ServerAction, SlotRef, UiEvent, WindowId};

fn item(slot: i64, name: &str, kind: i64, qty: i64) -> ui::ItemInstance {
    ui::ItemInstance {
        i: slot,
        name: name.into(),
        qty,
        equip_slot: kind,
        equippable: kind < 9,
        item_class: 1,
        ..Default::default()
    }
}

fn blade(slot: i64) -> ui::ItemInstance {
    item(slot, "虎影刀", 6, 1)
}

/// The sheet is on screen for a level 50 player with `operation` chosen.
struct Phone {
    model: ui::UiModel,
    world: ui::WorldSnapshot,
    sheet: CraftSheet,
    now_ms: u64,
}

impl Phone {
    fn new(operation: i32) -> Self {
        let mut world = ui::WorldSnapshot::default();
        world.char.level = 50;
        world.char.gold = 1_000_000;
        world.char.numen = 1_000_000;
        let mut phone = Self {
            model: ui::UiModel::default(),
            world,
            sheet: CraftSheet::default(),
            now_ms: 1_000,
        };
        phone.frame(true);
        phone.tap("craft_op", "", operation);
        phone
    }

    fn send(&mut self, events: Vec<UiEvent>) -> Vec<ServerAction> {
        events
            .into_iter()
            .flat_map(|event| dispatch_with_world(&mut self.model, event, &mut self.world))
            .collect()
    }

    /// One frame of the sheet's own bookkeeping.
    fn frame(&mut self, shown: bool) -> Vec<ServerAction> {
        let events = self
            .sheet
            .step(&self.model, &self.world, shown, self.now_ms);
        self.send(events)
    }

    /// `UIKit.act(verb, arg, a)` of the page.
    fn tap(&mut self, verb: &str, arg: &str, a: i32) -> Vec<ServerAction> {
        let mut events = Vec::new();
        let mut direct = crate::Actions::default();
        execute_commands(
            vec![MobileCmd {
                verb: verb.into(),
                arg: arg.into(),
                a,
                b: 0,
            }],
            &mut MobileRuntimeState::default(),
            true,
            1.0,
            &mut Vec::new(),
            &self.world,
            &mut self.model,
            &mut crate::Walker::default(),
            &crate::MapGrid::default(),
            &mut direct,
            &mut events,
            &mut Default::default(),
        );
        assert!(
            direct.0.is_empty(),
            "{verb} goes through the shared reducer"
        );
        self.send(events)
    }

    fn confirm(&mut self) -> Vec<ServerAction> {
        self.send(vec![UiEvent::ModalConfirm])
    }

    fn notice(&self) -> &str {
        match &self.model.modal {
            Some(ui::Modal::Notice { msg, .. }) => msg,
            _ => panic!("no notice on screen"),
        }
    }
}

#[test]
fn destroy_identify_bind_and_repair_need_no_recipe() {
    for action in [20, 19, 13, 18, 10, 11, 17, 16] {
        // Arrange
        let mut phone = Phone::new(action);
        phone.world.bag.push(blade(7));
        let put = phone.tap("craft_add_bag", "", 7);
        phone.world.craft.push(blade(0));
        phone.world.bag.clear();
        let page = project_craft(&phone.model, &phone.world);

        // Act
        phone.tap("craft_start", "", 1);
        let sent = phone.confirm();

        // Assert
        assert_eq!(
            put,
            [ServerAction::MoveItem {
                from: SlotRef::Bag(7),
                to: SlotRef::LifeSkill(0)
            }]
        );
        assert_eq!(page["needsRecipe"], false, "operation {action}");
        assert!(
            page["blocked"].is_null(),
            "operation {action}: {}",
            page["blocked"]
        );
        assert_eq!(
            sent,
            [ServerAction::Craft {
                action: action as u8,
                recipe: String::new(),
                quantity: 1
            }]
        );
    }
}

#[test]
fn an_empty_box_turns_the_button_off_with_a_reason() {
    // Arrange
    let mut phone = Phone::new(20);

    // Act
    let page = project_craft(&phone.model, &phone.world);
    let sent = phone.tap("craft_start", "", 1);

    // Assert
    assert_eq!(page["blocked"], "请先放入物品");
    assert!(sent.is_empty());
    assert_eq!(phone.notice(), "请先放入物品");
}

#[test]
fn enhancing_away_from_ouyezi_never_purifies_the_item() {
    // Arrange
    let mut phone = Phone::new(0);
    phone.world.craft.push(blade(0));

    // Act
    let sent = phone.tap("workshop_enhance", "", 0);

    // Assert
    assert!(sent.is_empty(), "{sent:?}");
    assert_eq!(phone.notice(), "只有在欧冶子那里才能强化");
    assert_eq!(project_tools(&phone.model, &phone.world)["atSmith"], false);
}

#[test]
fn auto_enhance_aims_as_high_as_the_item_goes() {
    for (class, cap) in [(1, None), (4, Some(16))] {
        // Arrange
        let mut phone = Phone::new(0);
        phone.world.craft.push(ui::ItemInstance {
            item_class: class,
            ..blade(0)
        });
        phone.world.equipment_upgrade.open = true;
        let star_cap = xlqy_core::equipment_workshop::enhance_preview(&phone.world).star_cap;

        // Act
        phone.tap("auto_enhance_target", "", 99);

        // Assert
        assert_eq!(phone.world.auto_enhance.target_star, star_cap);
        assert!(cap.is_none_or(|cap| cap == star_cap));
    }
}

#[test]
fn inlay_stays_open_while_the_sheet_shows_and_closes_with_it() {
    // Arrange
    let mut phone = Phone::new(12);
    phone.world.craft.push(blade(0));

    // Act
    let opened = phone.tap("craft_start", "", 1);
    phone.world.equipment_inlay.snapshot = Some(EquipmentInlaySnapshot::default());
    phone.tap("workshop_owned_gems", "", 0);
    let shown = phone.world.equipment_inlay.open;
    phone.world.craft.clear();
    let left = phone.frame(false);

    // Assert
    assert_eq!(
        opened,
        [ServerAction::EquipmentInlay(EquipmentInlayRequest::Preview)]
    );
    assert!(shown);
    assert!(left.contains(&ServerAction::EquipmentInlay(EquipmentInlayRequest::Close)));
    assert!(!phone.world.equipment_inlay.open);
}

#[test]
fn leaving_the_sheet_empties_the_box_then_closes_the_window() {
    // Arrange
    let mut phone = Phone::new(20);
    phone.world.craft = vec![blade(0), blade(1)];

    // Act
    let moves = phone.frame(false);
    let waiting = phone.frame(false);
    phone.world.craft.clear();
    phone.now_ms += 2_000;
    phone.frame(false);

    // Assert
    assert_eq!(
        moves,
        [
            ServerAction::MoveItem {
                from: SlotRef::LifeSkill(0),
                to: SlotRef::Bag(0)
            },
            ServerAction::MoveItem {
                from: SlotRef::LifeSkill(1),
                to: SlotRef::Bag(1)
            },
        ]
    );
    assert!(waiting.is_empty(), "moves are sent once per answer time");
    assert!(!phone.model.is_open(WindowId::LifeSkill));
}

#[test]
fn leaving_during_a_piece_keeps_its_materials_in_the_box() {
    // Arrange
    let mut phone = Phone::new(7);
    phone.world.craft = vec![item(0, "止血草", 10, 4)];
    phone.world.craft_result = Some(ui::CraftResult {
        phase: ui::CraftPhase::Pending,
        ok: true,
        ..Default::default()
    });

    // Act
    let during = phone.frame(false);
    phone.world.craft_result = None;
    let after = phone.frame(false);

    // Assert
    assert!(during.is_empty());
    assert_eq!(after.len(), 1);
}

#[test]
fn every_source_button_opens_a_page_of_the_activity_sheet() {
    use xlqy_core::equipment_workshop::MaterialSource;
    for source in [
        MaterialSource::enhance_gem(),
        MaterialSource::refine_stone(),
        MaterialSource::inlay_gem(),
        MaterialSource::for_material("神器碎片"),
        MaterialSource::for_material("坐骑灵羽"),
    ] {
        // Arrange
        let mut phone = Phone::new(0);
        let tab = source.tab.id();

        // Act
        phone.tap("workshop_source", tab, 0);

        // Assert
        assert_eq!(crate::daily_projection::active_tab(&phone.model), tab);
    }
}

#[test]
fn medicine_page_knows_how_many_the_bag_is_enough_for() {
    // Arrange
    let mut phone = Phone::new(7);
    phone.world.skills.push(ui::SkillEntry {
        name: "制药".into(),
        level: 3,
        ..Default::default()
    });
    phone.world.craft_recipes = vec![ui::CraftRecipeDef {
        action: 7,
        recipe: "止血散".into(),
        output_item_name: "止血散".into(),
        output_quantity: 1,
        required_skill: "制药".into(),
        available: true,
        ingredients: vec![ui::CraftIngredientDef {
            item_name: "止血草".into(),
            quantity: 2,
            available: true,
            ..Default::default()
        }],
        ..Default::default()
    }]
    .into();
    phone.world.bag.push(item(0, "止血草", 10, 25));
    let page = project_craft(&phone.model, &phone.world);

    // Act
    phone.tap("craft_start", "", 12);
    let sent = phone.confirm();

    // Assert
    assert_eq!(page["needsRecipe"], true);
    assert_eq!(page["maxPieces"], 12);
    assert_eq!(
        sent,
        [ServerAction::Craft {
            action: 7,
            recipe: "止血散".into(),
            quantity: 12
        }]
    );
}
