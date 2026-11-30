use super::{Command, Observation, Outcome, State};
use xlqy3_shared::assistant_escape::Config;

/// One admitted source MainLoop callback. callback_count is m_Timer, not Unix
/// time and not a counter restarted on escape entry or Run/Stop/config saves.
pub(crate) fn step(
    state: State,
    config: &Config,
    actor: &Observation,
    callback_count: u64,
) -> Outcome {
    let mut outcome = Outcome {
        state,
        commands: vec![],
    };
    if !actor.running {
        outcome.state = State::Normal;
        return outcome;
    }
    if actor.dead {
        return outcome;
    }
    match state {
        State::Normal => {
            if actor.casting_or_gathering || !config.enabled {
                return outcome;
            }
            let rows = [config.green, config.blue, config.purple, config.gold];
            if let Some(index) = rows
                .iter()
                .zip(actor.within_700)
                .position(|(on, near)| *on && near)
            {
                outcome.state = State::Escaping {
                    minimum_class: index as u8 + 1,
                };
                outcome.commands.push(Command::ResetNpcName);
            }
            // AutoEscape changes state only. No RandomMove until OnEscape on
            // the following callback, even if count %4 == 0 now.
        }
        State::Escaping { minimum_class } => {
            let near = minimum_class
                .checked_sub(1)
                .and_then(|index| actor.within_800.get(usize::from(index)))
                .copied()
                .unwrap_or(false);
            if near {
                outcome.commands.push(Command::RandomMove {
                    reuse_destination: actor.moving,
                });
            } else if callback_count % 4 == 0 {
                outcome.state = State::Normal;
            }
            // OnEscape never rechecks the master/checkboxes, or OnNormal's
            // cast/gather gate. The normal handler owns movement acceptance.
        }
    }
    outcome
}
