use super::*;
use crate::{decode::S2cKind, proto::wrapper::xlqy3::proto as p};
use xlqy_core::equipment_refine::EquipmentRefineRequest;

fn state_frame(reject: p::EquipmentRefineReject, stat: u8) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::new();
    let line = p::RefineLine::create(
        &mut b,
        &p::RefineLineArgs {
            stat: p::RefineStat(stat),
            tier: p::RefineTier::Gold,
            value: 60,
        },
    );
    let candidate = b.create_vector(&[line]);
    let item_name = b.create_string("霜冥刃");
    let state = p::S2cEquipmentRefineState::create(
        &mut b,
        &p::S2cEquipmentRefineStateArgs {
            reject,
            item_name: Some(item_name),
            item_class: 4,
            line_slots: 3,
            candidate: Some(candidate),
            stone_cost: 2,
            stones_available: 9,
            purple_pity: 20,
            gold_pity: 100,
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut b,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cEquipmentRefineState,
            msg: Some(state.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}

fn decode_frame(bytes: &[u8]) -> S2cKind {
    let wrapper = flatbuffers::size_prefixed_root::<p::S2cWrapper>(bytes).expect("frame");
    decode(&wrapper)
}

#[test]
fn refine_state_decodes_its_candidate_and_costs() {
    // Arrange
    let bytes = state_frame(p::EquipmentRefineReject::EquipmentRefineRejectNone, 10);

    // Act
    let decoded = decode_frame(&bytes);

    // Assert
    let S2cKind::EquipmentRefine(snapshot) = decoded else {
        panic!("not a refine state");
    };
    assert_eq!(snapshot.item_name, "霜冥刃");
    assert_eq!((snapshot.line_slots, snapshot.stone_cost), (3, 2));
    assert_eq!(snapshot.candidate[0].text(), "火系攻击 +60（传说）");
}

#[test]
fn unknown_stat_or_reject_fails_closed() {
    // Arrange
    let bad_stat = state_frame(p::EquipmentRefineReject::EquipmentRefineRejectNone, 99);
    let bad_reject = state_frame(p::EquipmentRefineReject(42), 1);

    // Act
    let decoded = [decode_frame(&bad_stat), decode_frame(&bad_reject)];

    // Assert
    assert!(decoded
        .iter()
        .all(|kind| matches!(kind, S2cKind::Invalid(_))));
}

#[test]
fn roll_command_carries_its_lock_mask() {
    // Arrange
    let request = EquipmentRefineRequest::Roll { lock_mask: 0b10 };

    // Act
    let bytes = command(&request);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).expect("frame");
    let message = wrapper.msg_as_c2s_equipment_refine().expect("refine");
    assert_eq!(message.action(), p::EquipmentRefineAction::Roll);
    assert_eq!(message.lock_mask(), 0b10);
}
