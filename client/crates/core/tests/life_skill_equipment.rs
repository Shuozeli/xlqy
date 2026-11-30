//! 生活技能 box ↔ worn equipment and the 欧冶子 强化 confirmation.
//!
//! Combined.cpp `OnMouseDown` swaps `GpEquip->GetPickItem()` into the box
//! whatever list it was picked from, so worn equipment goes straight into the
//! box (and back) without visiting the bag. `GmFuncEnhanceItem` opens the box
//! and `KmCombined::EnhanceItem` asks 确定开始强化吗？ before anything runs.
mod common;
use common::sim;
use xlqy_core::{
    craft_start::ENHANCE_ACTION, EquipSlot, Modal, ModalOwner, ModalView, ServerAction, SlotRef,
    UiEvent, WindowId,
};

fn head() -> SlotRef {
    SlotRef::Equip(EquipSlot::from_idx(0).unwrap())
}

#[test]
fn worn_equipment_drops_straight_into_the_life_skill_box() {
    // Arrange: wear 暗龙冠 (bag 1) on the head slot.
    let mut s = sim();
    s.dispatch_all(&["open:Inventory", "open:LifeSkill", "slotclick:Bag:1", "slotclick:Equip:0"]);
    assert_eq!(s.verbs_sent(), vec!["equip"]);
    s.clear_sent();

    // Act: pick it off the paper doll and drop it on a box slot.
    s.dispatch_all(&["slotclick:Equip:0", "slotclick:LifeSkill:4"]);

    // Assert
    assert_eq!(
        s.actions_sent(),
        &[ServerAction::MoveItem {
            from: head(),
            to: SlotRef::LifeSkill(4),
        }]
    );
    assert!(s.view().cursor.is_none(), "the server owns the move");
}

#[test]
fn box_equipment_goes_back_onto_its_paper_doll_slot() {
    // Arrange: 暗龙冠 sits in box slot 5.
    let mut s = sim();
    let mut helmet = s
        .backend
        .world
        .bag
        .iter()
        .find(|item| item.name == "暗龙冠")
        .cloned()
        .expect("fixture helmet");
    s.backend.world.bag.retain(|item| item.name != "暗龙冠");
    helmet.i = 5;
    s.backend.world.craft.push(helmet);
    s.dispatch_all(&["open:Inventory", "open:LifeSkill"]);

    // Act
    s.dispatch_all(&["slotclick:LifeSkill:5", "slotclick:Equip:0"]);

    // Assert
    assert_eq!(
        s.actions_sent(),
        &[ServerAction::MoveItem {
            from: SlotRef::LifeSkill(5),
            to: head(),
        }]
    );
}

#[test]
fn box_equipment_over_the_wrong_paper_doll_slot_stays_on_the_cursor() {
    // Arrange
    let mut s = sim();
    let mut helmet = s
        .backend
        .world
        .bag
        .iter()
        .find(|item| item.name == "暗龙冠")
        .cloned()
        .expect("fixture helmet");
    helmet.i = 2;
    s.backend.world.craft.push(helmet);
    s.dispatch_all(&["open:Inventory", "open:LifeSkill"]);

    // Act: a helmet over the weapon slot.
    s.dispatch_all(&["slotclick:LifeSkill:2", "slotclick:Equip:7"]);

    // Assert
    assert!(s.actions_sent().is_empty());
    let cursor = s.view().cursor.expect("the helmet stays held");
    assert_eq!(cursor.source, SlotRef::LifeSkill(2));
}

#[test]
fn enhance_prompt_opens_the_life_skill_window_and_asks_before_enhancing() {
    // Arrange
    let mut s = sim();
    let sentence = "第1步强化需要消耗：强化宝石1颗；金钱200两；元神20个；成功概率90％，若失败倒退0步；确定开始强化吗？";

    // Act
    s.dispatch_event(UiEvent::EnhancePrompt(sentence.into()));

    // Assert: the window is open, the KmMessageBox asks, nothing is sent yet.
    let view = s.view();
    assert!(view.windows_open.contains(&WindowId::LifeSkill));
    assert!(view.life_skill.is_some());
    assert!(matches!(
        view.modal,
        Some(ModalView::Confirm { owner: ModalOwner::Craft, ref msg }) if msg == sentence
    ));
    assert!(s.actions_sent().is_empty());

    // Act: 确定 runs RealEnhanceItem.
    s.dispatch_event(UiEvent::ModalConfirm);

    // Assert
    assert_eq!(
        s.actions_sent(),
        &[ServerAction::Craft {
            action: ENHANCE_ACTION,
            recipe: String::new(),
            quantity: 1,
        }]
    );
    assert!(s.view().modal.is_none());
}

#[test]
fn enhance_prompt_cancel_sends_nothing() {
    // Arrange
    let mut s = sim();
    s.dispatch_event(UiEvent::EnhancePrompt("确定开始强化吗？".into()));

    // Act
    s.dispatch_event(UiEvent::ModalCancel);

    // Assert
    assert!(s.actions_sent().is_empty());
    assert!(s.view().modal.is_none());
    assert!(s.view().windows_open.contains(&WindowId::LifeSkill));
}

#[test]
fn empty_box_enhance_prompt_only_opens_the_window() {
    // Arrange
    let mut s = sim();

    // Act
    s.dispatch_event(UiEvent::EnhancePrompt(String::new()));

    // Assert: EnhanceItem returns before ShowMessage without an item.
    assert!(s.view().windows_open.contains(&WindowId::LifeSkill));
    assert!(s.model.modal.is_none());
    assert!(xlqy_core::craft_start::enhance_confirm(String::new()).is_none());
    assert!(matches!(
        xlqy_core::craft_start::enhance_confirm("x".into()),
        Some(Modal::Confirm {
            on_ok: ServerAction::Craft {
                action: ENHANCE_ACTION,
                ..
            },
            ..
        })
    ));
}

#[test]
fn enhance_action_needs_no_recipe_and_start_button_never_sends_it() {
    // Assert: 强化 is recipe-less, and CombItem's popup never builds action 21.
    assert!(!xlqy_core::craft_start::needs_recipe(ENHANCE_ACTION));
    assert!(xlqy_core::craft_start::popup(ENHANCE_ACTION, String::new(), 1).is_none());
}

#[test]
fn holding_a_life_skill_item_removes_it_from_the_box_slot() {
    // Arrange
    let mut s = sim();
    let mut helmet = s
        .backend
        .world
        .bag
        .iter()
        .find(|item| item.name == "暗龙冠")
        .cloned()
        .expect("fixture helmet");
    helmet.i = 3;
    s.backend.world.craft.push(helmet);
    s.dispatch("open:LifeSkill");
    assert_eq!(
        s.view().life_skill.unwrap().slots[3]
            .as_ref()
            .map(|item| item.name.as_str()),
        Some("暗龙冠")
    );

    // Act: pick it up onto the cursor.
    s.dispatch("slotclick:LifeSkill:3");

    // Assert: the cursor carries it and the box slot renders empty.
    let view = s.view();
    let cursor = view.cursor.expect("cursor holds picked craft item");
    assert_eq!(cursor.name, "暗龙冠");
    assert_eq!(cursor.source, SlotRef::LifeSkill(3));
    assert!(
        view.life_skill.unwrap().slots[3].is_none(),
        "picked life-skill slot must render empty while on the cursor"
    );
}
