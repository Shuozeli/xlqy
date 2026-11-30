use xlqy_core::{Stat, UiEvent};

use crate::{client::*, command::ClientCommand};

#[test]
fn ui_actions_emit_typed_effects_without_running_io() {
    let mut state = ClientState::default();
    update(&mut state, ClientEvent::Ui(UiEvent::AllocStat(Stat::Str)));
    let effects = update(&mut state, ClientEvent::Ui(UiEvent::ConfirmAlloc));
    assert_eq!(
        effects,
        [ClientEffect::Send(ClientCommand::AllocateStat {
            stat: Stat::Str,
            points: 1,
        })]
    );
}

#[test]
fn invalid_reducer_output_is_an_observable_rejection() {
    let mut state = ClientState::default();
    let effects = update(&mut state, ClientEvent::Ui(UiEvent::SetPortrait(-1)));
    assert!(matches!(
        effects.as_slice(),
        [ClientEffect::CommandRejected(_)]
    ));
    assert_eq!(state.world.char.portrait, 0);
}

#[test]
fn portrait_is_updated_optimistically_while_typed_command_is_sent() {
    let mut state = ClientState::default();
    state.world.char.portrait = 3;

    let effects = update(&mut state, ClientEvent::Ui(UiEvent::SetPortrait(4)));

    assert_eq!(state.world.char.portrait, 4);
    assert_eq!(
        effects,
        [ClientEffect::Send(ClientCommand::SetPortrait { index: 4 })]
    );
}

#[test]
fn portrait_above_source_range_is_rejected_without_local_mutation() {
    let mut state = ClientState::default();
    state.world.char.portrait = 3;

    let effects = update(&mut state, ClientEvent::Ui(UiEvent::SetPortrait(51)));

    assert_eq!(state.world.char.portrait, 3);
    assert!(matches!(
        effects.as_slice(),
        [ClientEffect::CommandRejected(_)]
    ));
}
