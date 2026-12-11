use super::*;
use crate::encode::{decode_c2s, decode_s2c, encode_c2s, encode_s2c};
use crate::equipment_progression::{RefineLine, RefineStat, RefineTier};
use crate::models::{C2sMsg, ItemSlot, S2cMsg};

fn line(stat: RefineStat, tier: RefineTier, value: i32) -> RefineLine {
    RefineLine { stat, tier, value }
}

#[test]
fn roll_command_round_trips_with_its_lock_mask() {
    // Arrange
    let msg = C2sMsg::EquipmentRefine {
        action: EquipmentRefineAction::Roll,
        lock_mask: 0b101,
    };

    // Act
    let decoded = decode_c2s(&encode_c2s(&msg)).expect("decode");

    // Assert
    assert!(matches!(
        decoded,
        C2sMsg::EquipmentRefine {
            action: EquipmentRefineAction::Roll,
            lock_mask: 0b101
        }
    ));
}

#[test]
fn refine_state_round_trips_lines_candidate_and_pity() {
    // Arrange
    let state = EquipmentRefineState {
        reject: EquipmentRefineReject::CandidatePending,
        message: "请先选择保留或放弃上一次的洗练结果".into(),
        item_name: "霜冥刃".into(),
        item_class: 4,
        line_slots: 3,
        lines: vec![line(RefineStat::PhysicalAttackPercent, RefineTier::Blue, 4)],
        candidate: vec![
            line(RefineStat::FireAttack, RefineTier::Gold, 60),
            line(RefineStat::DodgePercent, RefineTier::White, 1),
            line(RefineStat::LifePercent, RefineTier::Purple, 6),
        ],
        lock_mask: 0,
        stone: "洗练石".into(),
        stone_cost: 1,
        stones_available: 12,
        rolls_since_purple: 7,
        rolls_since_gold: 42,
        purple_pity: 20,
        gold_pity: 100,
    };

    // Act
    let decoded =
        decode_s2c(&encode_s2c(&S2cMsg::EquipmentRefineState(state.clone()))).expect("decode");

    // Assert
    let S2cMsg::EquipmentRefineState(decoded) = decoded else {
        panic!("wrong message");
    };
    assert_eq!(decoded, state);
}

#[test]
fn item_slot_progression_fields_round_trip_on_the_inventory_frame() {
    // Arrange
    let item = ItemSlot {
        name: "霜冥刃".into(),
        quantity: 1,
        kind: 6,
        inlay_stacks: vec![crate::equipment_progression::InlayStack {
            stat: crate::equipment_progression::InlayStat::FireAttack,
            count: 3,
            bonus: 24,
        }],
        refine_lines: vec![line(RefineStat::IceDefense, RefineTier::Blue, 12)],
        ..ItemSlot::default()
    };
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let (inlay_stacks, lines) = build_item_progression(&mut b, &item);
    let name = b.create_string(&item.name);
    let slot = crate::proto::wrapper::xlqy3::proto::ItemSlot::create(
        &mut b,
        &crate::proto::wrapper::xlqy3::proto::ItemSlotArgs {
            name: Some(name),
            inlay_stacks,
            refine_lines: lines,
            ..Default::default()
        },
    );
    b.finish(slot, None);

    // Act
    let decoded =
        flatbuffers::root::<crate::proto::wrapper::xlqy3::proto::ItemSlot>(b.finished_data())
            .expect("verify");

    // Assert
    assert_eq!(
        inlay_stacks_from_wire(decoded.inlay_stacks()),
        item.inlay_stacks
    );
    assert_eq!(
        refine_lines_from_wire(decoded.refine_lines()),
        item.refine_lines
    );
}
