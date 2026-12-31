//! 仙侣助手 runtime status text (phase and stop reason wire values), shared
//! by the graphical 仙侣助手 window and the text web client.

/// Status text of a wire `AssistantPhase` value.
pub fn phase_label(phase: u8) -> &'static str {
    match phase {
        0 => crate::tr!("已停止"),
        1 => crate::tr!("寻找目标"),
        2 => crate::tr!("追击目标"),
        3 => crate::tr!("正在下坐骑"),
        4 => crate::tr!("选择技能"),
        5 => crate::tr!("等待动作确认"),
        6 => crate::tr!("技能施放中"),
        7 => crate::tr!("等待恢复"),
        8 => crate::tr!("已暂停"),
        9 => crate::tr!("正在停止"),
        10 => crate::tr!("自动打坐"),
        11 => crate::tr!("自动逃跑"),
        12 => crate::tr!("自动兑换"),
        _ => crate::tr!("未知状态"),
    }
}

/// Whether a wire phase means the runtime is active.
pub fn phase_is_running(phase: u8) -> bool {
    (1..=12).contains(&phase)
}

/// Why the runtime stopped (wire `AssistantStopReason`); none for 0.
pub fn stop_reason_label(reason: u8) -> Option<&'static str> {
    match reason {
        0 => None,
        1 => Some(crate::tr!("用户停止")),
        2 => Some(crate::tr!("已由手动操作接管")),
        3 => Some(crate::tr!("角色死亡")),
        4 => Some(crate::tr!("地图已切换")),
        5 => Some(crate::tr!("正在进行互斥操作")),
        6 => Some(crate::tr!("没有在线控制端")),
        7 => Some(crate::tr!("没有可用技能")),
        8 => Some(crate::tr!("状态同步异常")),
        9 => Some(crate::tr!("服务端已重启")),
        _ => Some(crate::tr!("未知停止原因")),
    }
}

#[cfg(test)]
mod tests;
