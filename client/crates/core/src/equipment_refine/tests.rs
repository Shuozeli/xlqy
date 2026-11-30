use super::*;
use crate::equipment_progression::{RefineLine, RefineTier};
use crate::equipment_progression::RefineStat;

fn line(tier: RefineTier) -> RefineLine {
    RefineLine {
        stat: RefineStat::FireAttack,
        tier,
        value: 30,
    }
}

fn snapshot() -> EquipmentRefineSnapshot {
    EquipmentRefineSnapshot {
        item_name: "霜冥刃".into(),
        item_class: 4,
        line_slots: 3,
        lines: vec![line(RefineTier::Purple)],
        stone: "洗练石".into(),
        stone_cost: 1,
        stones_available: 5,
        purple_pity: 20,
        gold_pity: 100,
        ..EquipmentRefineSnapshot::default()
    }
}

fn opened() -> EquipmentRefineState {
    let mut state = EquipmentRefineState::default();
    state.apply_ui(EquipmentRefineUiEvent::Open);
    state.receive(snapshot());
    state
}

fn press(state: &mut EquipmentRefineState, event: EquipmentRefineUiEvent) -> EquipmentRefineRequest {
    state.apply_ui(event);
    event.request()
}

#[test]
fn open_asks_for_a_preview_and_shows_every_slot() {
    // Arrange
    let mut state = EquipmentRefineState::default();

    // Act
    let request = press(&mut state, EquipmentRefineUiEvent::Open);
    state.receive(snapshot());

    // Assert
    assert_eq!(request, EquipmentRefineRequest::Preview { lock_mask: 0 });
    let view = view(&state).expect("open");
    assert_eq!(view.rows.len(), 3);
    assert_eq!(view.rows[0].current, "火系攻击 +30（稀有）");
    assert_eq!(view.rows[1].current, "（空）");
    assert!(view.rows[0].lockable && !view.rows[1].lockable);
    assert!(view.roll_enabled && !view.choice_enabled);
    assert_eq!(view.cost_line, "消耗：洗练石×1（现有5个）");
    assert_eq!(view.pity_line, "保底：0/20次必出稀有，0/100次必出传说");
}

#[test]
fn locking_a_line_rolls_with_the_mask() {
    // Arrange
    let mut state = opened();

    // Act
    let toggled = view(&state).unwrap().rows[0].toggled_mask;
    let lock = press(&mut state, EquipmentRefineUiEvent::SetLocks(toggled));
    state.receive(snapshot());
    let shown = view(&state).unwrap().lock_mask;
    let roll = press(&mut state, EquipmentRefineUiEvent::Roll(shown));

    // Assert
    assert_eq!(lock, EquipmentRefineRequest::Preview { lock_mask: 1 });
    assert_eq!(roll, EquipmentRefineRequest::Roll { lock_mask: 1 });
}

#[test]
fn a_candidate_enables_keep_and_discard_and_freezes_the_locks() {
    // Arrange
    let mut state = opened();
    let mut rolled = snapshot();
    rolled.candidate = vec![line(RefineTier::Gold); 3];

    // Act
    state.receive(rolled);

    // Assert
    let view = view(&state).unwrap();
    assert!(view.choice_enabled && !view.roll_enabled);
    assert_eq!(view.rows[2].candidate, "火系攻击 +30（传说）");
    assert!(view.rows.iter().all(|row| !row.lockable));
}

#[test]
fn not_open_closes_the_view_and_inventory_asks_for_a_refresh() {
    // Arrange
    let mut state = opened();
    state.inventory_changed();
    let refresh = state.take_refresh();

    // Act
    state.receive(EquipmentRefineSnapshot {
        reject: EquipmentRefineReject::NotOpen,
        ..EquipmentRefineSnapshot::default()
    });

    // Assert
    assert_eq!(refresh, Some(EquipmentRefineRequest::Preview { lock_mask: 0 }));
    assert!(view(&state).is_none());
}
