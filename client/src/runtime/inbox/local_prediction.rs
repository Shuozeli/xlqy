//! Local combat input started before the server answers, as the original
//! client does, plus the basic-attack outcomes the renderer replays.
//!
//! `KmNpc::DoAttack` (blade2/src/KmNpc.cpp:319-370) changes to NPC_ATTACK and
//! only then sends the attack; `KmNpc::DoMagic` (KmNpc.cpp:371-413) likewise
//! enters NPC_MAGIC before `SendSpcMagic`. The remake keeps the server
//! authoritative: an Accepted outcome confirms the running pose without
//! restarting it, and a Rejected outcome cancels it.

use std::sync::{LazyLock, Mutex};

use super::pending_action::PendingActorAction;

/// The local player's current basic-attack swing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LocalSwing {
    pub(crate) target_id: String,
    /// Started locally on click; the server has not answered yet.
    pub(crate) awaiting_server: bool,
    /// The `m_DirFrm - 3` hit frame has shown its 受伤 effect.
    pub(crate) hit_shown: bool,
}

pub(crate) static LOCAL_SWING: LazyLock<Mutex<Option<LocalSwing>>> =
    LazyLock::new(|| Mutex::new(None));

/// Local 法术 prediction requests and server rejections, consumed by the
/// cast presentation (`advance_vfx`), which owns the cast animation.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct CastPrediction {
    pub(crate) requested: bool,
    pub(crate) rejected: bool,
    pub(crate) action: Option<&'static str>,
}

pub(crate) static CAST_PREDICTION: LazyLock<Mutex<CastPrediction>> =
    LazyLock::new(|| Mutex::new(CastPrediction::default()));

/// Remote warrior ultimate cast actions (`KmNpc::GreatAction`), drained by
/// `remote_action::pose::apply_outcomes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RemoteCastAction {
    pub(crate) actor_id: String,
    pub(crate) cast_id: String,
    pub(crate) action: &'static str,
}

pub(crate) static REMOTE_CAST_ACTION_INBOX: LazyLock<Mutex<Vec<RemoteCastAction>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

/// Basic-attack outcomes of every actor in transport order, drained by the
/// remote actor presentation (peer swings, monster hit alignment).
pub(crate) static COMBAT_OUTCOME_INBOX: LazyLock<Mutex<Vec<xlqy_wire::ActionOutcome>>> =
    LazyLock::new(|| Mutex::new(Vec::new()));

const BASIC_ATTACK: u8 = 1;
const SKILL: u8 = 2;
const ACCEPTED: u8 = 1;
const REJECTED: u8 = 2;
const MAX_QUEUED_OUTCOMES: usize = 64;

/// Platform route for one decoded action result.
pub(crate) fn record_combat_outcome(outcome: &xlqy_wire::ActionOutcome) {
    if outcome.kind == SKILL && outcome.result == REJECTED {
        let mut prediction = CAST_PREDICTION.lock().unwrap();
        prediction.rejected = true;
        // The refusal can come before the pose has even started.
        prediction.requested = false;
    }
    if outcome.kind != BASIC_ATTACK {
        return;
    }
    let mut inbox = COMBAT_OUTCOME_INBOX.lock().unwrap();
    inbox.push(outcome.clone());
    if inbox.len() > MAX_QUEUED_OUTCOMES {
        let excess = inbox.len() - MAX_QUEUED_OUTCOMES;
        inbox.drain(..excess);
    }
}

/// A basic-attack clip: 攻01, 攻02, or the plain 攻击 (`NPC_ATTACK`) a
/// transformed hero's forced swing uses. Every source basic-attack clip name
/// starts with 攻.
pub(crate) fn is_swing_clip(action: &str) -> bool {
    action.starts_with('攻')
}

/// Record a swing started locally on click.
pub(crate) fn start_predicted_swing(swing: &mut Option<LocalSwing>, target_id: &str) {
    *swing = Some(LocalSwing {
        target_id: target_id.to_owned(),
        awaiting_server: true,
        hit_shown: false,
    });
}

/// The pose change one local basic-attack outcome asks for.
///
/// * Accepted for the predicted target: the running swing is confirmed and
///   keeps playing (`None`, no second animation).
/// * Accepted otherwise (a server-repeated swing): start the server's clip.
/// * Rejected while a predicted swing waits: cancel it (an empty action).
pub(crate) fn reconcile_swing(
    swing: &mut Option<LocalSwing>,
    local_actor_id: &str,
    outcome: &xlqy_wire::ActionOutcome,
) -> Option<PendingActorAction> {
    if outcome.kind != BASIC_ATTACK || outcome.actor_id != local_actor_id {
        return None;
    }
    let predicted = swing
        .as_ref()
        .is_some_and(|swing| swing.awaiting_server && swing.target_id == outcome.target_id);
    match outcome.result {
        ACCEPTED if predicted => {
            if let Some(swing) = swing.as_mut() {
                swing.awaiting_server = false;
            }
            None
        }
        // 攻01/攻02, or 攻击 for a transformed hero's forced swing (`NPC_ATTACK`).
        ACCEPTED if is_swing_clip(&outcome.ability) => {
            *swing = Some(LocalSwing {
                target_id: outcome.target_id.clone(),
                awaiting_server: false,
                hit_shown: false,
            });
            Some(PendingActorAction {
                action: outcome.ability.clone(),
                direction: Some(outcome.direction),
            })
        }
        REJECTED if predicted => {
            *swing = None;
            Some(PendingActorAction {
                action: String::new(),
                direction: None,
            })
        }
        _ => None,
    }
}
