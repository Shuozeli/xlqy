//! 自动强化 frame step: one normal 强化 step per authoritative result
//! (`xlqy_core::auto_enhance`), driven from the UI state system.

/// Advance the run for this frame; `true` when the next step must be sent.
/// A closed 生活技能 window ends a running 自动强化.
pub fn tick(world: &mut xlqy_core::WorldSnapshot, life_skill_open: bool, now_ms: u64) -> bool {
    let mut lines = Vec::new();
    let step = if life_skill_open {
        let tick = world.auto_enhance.tick(
            now_ms,
            &world.craft,
            world.craft_result_serial,
            world.craft_result.as_ref(),
        );
        lines = tick.lines;
        tick.step
    } else {
        lines.extend(world.auto_enhance.window_closed());
        false
    };
    for line in lines {
        xlqy_core::action_feedback::push_system_line(world, line);
    }
    step
}
