//! Dispatch for callers without a mouse.

use super::*;

#[cfg_attr(not(test), allow(dead_code))]
pub fn dispatch_ui_action<T: UiActionTransport>(
    transport: &mut T,
    world: &WorldSnapshot,
    action: &str,
    argument: &str,
    index: u64,
) -> Result<DispatchOutcome, DispatchError<T::Error>> {
    dispatch_ui_action_at(
        transport,
        world,
        action,
        argument,
        index,
        &SkillCursor::default(),
    )
}
