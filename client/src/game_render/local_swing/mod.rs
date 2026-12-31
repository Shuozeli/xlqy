//! The local player's basic-attack swing: started on click like
//! `KmNpc::DoAttack` (blade2/src/KmNpc.cpp:319-370), confirmed or cancelled by
//! the server outcome (`runtime::inbox::local_prediction`), and showing the
//! victim's 受伤 effect at the `m_DirFrm - 3` hit frame (`KmNpc::OnAttack`,
//! KmNpc.cpp:766-810; `KmNpc::BeAttacked`, KmNpc.cpp:1647-1690).

mod advance;
mod effect;
mod model;
mod quick_skill;

pub(crate) use advance::{advance, end_swing_for_cast, predict_routed};
pub(crate) use model::hit_frame;
pub(crate) use quick_skill::{admit_routed, admit_typed, check_cost_and_target};
#[cfg(test)]
pub(crate) use quick_skill::route_quick_skill;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod cast_motion_tests;
