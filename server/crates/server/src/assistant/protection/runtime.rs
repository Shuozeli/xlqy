use super::{Command, State, Token};
use crate::assistant::{escape, meditation, Intent, Phase, PlayerObservation, Runtime};
use xlqy3_shared::models::AssistantRuntimePhase;

impl Runtime {
    /// None permits this callback's OnNormal work; Some consumes it, including
    /// callbacks that only enter/leave a protection state without an action.
    pub(in crate::assistant) fn protection_tick(
        &mut self,
        player: &PlayerObservation,
        counter: u64,
    ) -> Option<Vec<Intent>> {
        let before = self.protection_state;
        if before == State::Normal
            && (self.pending_action_id.is_some()
                || self.pending_preparation.is_some()
                || player.casting_or_gathering)
        {
            return Some(vec![]);
        }
        let mut escape_actor = player.protection.escape.clone();
        escape_actor.running = self.phase != Phase::Idle;
        escape_actor.dead = player.dead;
        escape_actor.casting_or_gathering |= player.casting_or_gathering;
        let mut commands = vec![];
        if before != State::Sitting {
            let previous = match before {
                State::Escaping { minimum_class } => escape::State::Escaping { minimum_class },
                _ => escape::State::Normal,
            };
            let outcome = escape::step(
                previous,
                &player.protection.escape_config,
                &escape_actor,
                counter,
            );
            self.protection_state = match outcome.state {
                escape::State::Normal => State::Normal,
                escape::State::Escaping { minimum_class } => State::Escaping { minimum_class },
            };
            for command in outcome.commands {
                match command {
                    escape::Command::ResetNpcName => {
                        // Source resets cached names, not movement. DoRun or
                        // later GetDownMount owns actual motion cancellation.
                        self.target = None;
                        self.resource_resume_target = None;
                        self.pickup_resume_combat_target = None;
                        self.current_skill_id.clear();
                    }
                    escape::Command::RandomMove { .. } => commands.push(Command::RandomMove),
                }
            }
            if previous != escape::State::Normal || outcome.state != escape::State::Normal {
                return Some(self.protection_intents(before, commands));
            }
        }
        let mut sit_actor = player.protection.meditation.clone();
        sit_actor.running = self.phase != Phase::Idle;
        sit_actor.dead = player.dead;
        sit_actor.casting_or_gathering |= player.casting_or_gathering;
        // This is the result of the actual escape branch above, not a caller's
        // hardcoded no-escape assumption. OnSiting never reevaluates AutoEscape.
        sit_actor.escape_selected = matches!(self.protection_state, State::Escaping { .. });
        let previous = if before == State::Sitting {
            meditation::State::Sitting
        } else {
            meditation::State::Normal
        };
        let outcome = meditation::step(previous, &player.protection.meditation_config, &sit_actor);
        self.protection_state = match outcome.state {
            meditation::State::Normal => State::Normal,
            meditation::State::Sitting => State::Sitting,
        };
        for command in outcome.commands {
            commands.push(match command {
                meditation::Command::Stand => Command::Stand,
                meditation::Command::Dismount => Command::Dismount,
                meditation::Command::Sit => Command::Sit,
                // Re-evaluate RandomMove's pose at execution, after earlier
                // Stand/Dismount results, using its own remembered destination.
                meditation::Command::RandomMove { .. } => Command::RandomMove,
            });
        }
        if before == State::Sitting || self.protection_state == State::Sitting {
            Some(self.protection_intents(before, commands))
        } else {
            None
        }
    }

    fn protection_intents(&mut self, before: State, commands: Vec<Command>) -> Vec<Intent> {
        let mut intents = vec![];
        // Invalidate an unconsumed command on every admitted protection callback.
        self.next_protection_id = self.next_protection_id.saturating_add(1).max(1);
        if before != self.protection_state {
            intents.push(self.state_intent(None));
        }
        if !commands.is_empty() {
            intents.push(Intent::Protection {
                token: Token {
                    run_id: self.run_id,
                    revision: self.revision,
                    id: self.next_protection_id,
                    commands,
                },
            });
        }
        intents
    }

    pub(crate) fn protection_token_current(&self, token: &Token) -> bool {
        !matches!(self.phase, Phase::Idle | Phase::Suspended)
            && token.run_id == self.run_id
            && token.revision == self.revision
            && token.id == self.next_protection_id
    }

    pub(crate) fn claim_protection_token(&mut self, token: &Token) -> bool {
        if !self.protection_token_current(token) || self.consumed_protection_id == token.id {
            return false;
        }
        self.consumed_protection_id = token.id;
        true
    }

    pub(crate) fn protection_roam(&mut self, token: &Token) -> Option<Intent> {
        if !self.protection_token_current(token) {
            return None;
        }
        let mut intent = self.navigate_roam();
        if token.commands.contains(&Command::Dismount) {
            // The original synchronous OnSiting call still sees its old mount
            // bit until the network reply. Its fallback RandomMove does not
            // immediately remount, even though our server confirms inline.
            if let Intent::NavigateToRoam {
                allow_auto_mount, ..
            } = &mut intent
            {
                *allow_auto_mount = false;
            }
        }
        Some(intent)
    }

    pub(crate) fn presented_phase(&self) -> AssistantRuntimePhase {
        if matches!(self.phase, Phase::Idle | Phase::Suspended) {
            return super::super::phase_to_model(self.phase);
        }
        match self.protection_state {
            State::Normal => super::super::phase_to_model(self.phase),
            State::Sitting => AssistantRuntimePhase::Meditating,
            State::Escaping { .. } => AssistantRuntimePhase::Escaping,
        }
    }
}
