//! Quick-skill casting rules shared by every client: the press decision
//! (`KmGame::UseQuickSkill`), the local `KmSpc::UseSkill` gate with typed
//! refusals, live cooldowns with the cast in flight, and the queued cast
//! that waits for the hero to stand and dismount.

mod clock;
mod gate;
mod intent;
mod press;

pub use clock::{CastClock, InFlight, IN_FLIGHT_TIMEOUT_MS};
pub use gate::{
    check_cast, check_cost_and_target, learned, learned_level, quick_slot_skill, short_resource,
    CastRefusal, CastResource, GateInput,
};
pub use intent::{next_step, CastIntent, IntentStep, INTENT_TIMEOUT_MS};
pub use press::{decide, stop_at_next_point, QuickSkillPress, QuickSkillState, RunningPress};
