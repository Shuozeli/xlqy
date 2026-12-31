//! Player-visible text of the 活动任务 rows (task log title, requirement,
//! description, objective). Chinese templates wrapped in `tr!`; English
//! sessions get them through the task-snapshot localizer, which renders the
//! templates with glossary names for the map/monster/item arguments.

use xlqy3_shared::afk::{Commission, CommissionKind, DailyKind, DailyTask};
use xlqy3_shared::models::TaskObjectiveKind;

use super::declaration::{ActivityDecl, ActivityEvent, ActivityPeriod};

/// The task log category of every 活动任务.
pub(crate) fn task_type() -> &'static str {
    xlqy3_shared::tr!("活动任务")
}

pub(crate) fn commission_title(commission: &Commission) -> String {
    match commission.kind {
        CommissionKind::Kill => xlqy3_shared::tr!("每日委托：击败{}", commission.target),
        CommissionKind::Gather => xlqy3_shared::tr!("每日委托：采集{}", commission.target),
    }
}

pub(crate) fn commission_requirement(commission: &Commission) -> String {
    match commission.kind {
        CommissionKind::Kill => xlqy3_shared::tr!(
            "到{}击败{}，共{}只",
            commission.map,
            commission.target,
            commission.required
        ),
        CommissionKind::Gather => xlqy3_shared::tr!(
            "到{}采集{}，共{}次",
            commission.map,
            commission.target,
            commission.required
        ),
    }
}

pub(crate) fn commission_description() -> &'static str {
    xlqy3_shared::tr!("活动大使的每日委托：到数后自动完成并发放奖励，另加10点活跃度。当天有效，次日重置。")
}

pub(crate) fn daily_requirement(task: &DailyTask) -> String {
    match task.kind {
        DailyKind::Kill => {
            xlqy3_shared::tr!("到{}击败{}，共{}只", task.map, task.target, task.required)
        }
        DailyKind::Deliver => xlqy3_shared::tr!(
            "在每日日常里交{}，共{}个（{}等地可以得到）",
            task.target,
            task.required,
            task.map
        ),
    }
}

pub(crate) fn daily_description(kind: DailyKind) -> &'static str {
    match kind {
        DailyKind::Kill => xlqy3_shared::tr!(
            "每日任务：打到数量自动完成，队友打死的也算。完成后发放奖励，另加35点活跃度，再自选1样奖励。当天有效，次日重置。"
        ),
        DailyKind::Deliver => xlqy3_shared::tr!(
            "每日任务：材料自己挖、买、从仓库取都行，在每日日常里点「交付」。完成后发放奖励，另加35点活跃度，再自选1样奖励。当天有效，次日重置。"
        ),
    }
}

pub(crate) fn decl_title(decl: &ActivityDecl) -> &'static str {
    match decl.event {
        ActivityEvent::TowerFloorClear => xlqy3_shared::tr!("每日通天塔"),
        ActivityEvent::BeastValleyRun => xlqy3_shared::tr!("每日灵兽谷"),
        ActivityEvent::WindTerraceRun => xlqy3_shared::tr!("每日御风台"),
        ActivityEvent::WeekActivity => xlqy3_shared::tr!("本周活跃目标"),
        ActivityEvent::DungeonRun => xlqy3_shared::tr!("秘境历练"),
        ActivityEvent::CentralEliteKill => xlqy3_shared::tr!("华中手打除妖"),
        ActivityEvent::WorldBossKill => xlqy3_shared::tr!("每周世界首领征讨"),
        ActivityEvent::MaterialDelivery => match decl.period {
            ActivityPeriod::Daily => xlqy3_shared::tr!("华东材料筹备"),
            ActivityPeriod::Weekly => xlqy3_shared::tr!("每周物资大宗交付"),
        },
    }
}

pub(crate) fn decl_requirement(decl: &ActivityDecl) -> String {
    match decl.event {
        ActivityEvent::TowerFloorClear => {
            xlqy3_shared::tr!("从活动大使处进入通天塔，通关{}层（扫荡不算）", decl.count)
        }
        ActivityEvent::BeastValleyRun => {
            xlqy3_shared::tr!("从活动大使处进入灵兽谷，完成{}次", decl.count)
        }
        ActivityEvent::WindTerraceRun => {
            xlqy3_shared::tr!("从活动大使处进入御风台，完成{}次", decl.count)
        }
        ActivityEvent::WeekActivity => {
            xlqy3_shared::tr!("本周活跃达到{}点（每日活跃度累计）", decl.count)
        }
        ActivityEvent::DungeonRun => xlqy3_shared::tr!(
            "完成{}次副本：通天塔每通关1层、灵兽谷或御风台每完成1次都算1次",
            decl.count
        ),
        ActivityEvent::CentralEliteKill => {
            xlqy3_shared::tr!("在华中地图击败{}只绿名或蓝名精英", decl.count)
        }
        ActivityEvent::WorldBossKill => {
            xlqy3_shared::tr!("参与击败{}个世界首领", decl.count)
        }
        ActivityEvent::MaterialDelivery => xlqy3_shared::tr!(
            "在活动大使的今日日常里一次交{}个{}",
            decl.count,
            decl.item.as_deref().unwrap_or_default()
        ),
    }
}

pub(crate) fn decl_description(decl: &ActivityDecl) -> &'static str {
    match decl.period {
        ActivityPeriod::Daily => {
            xlqy3_shared::tr!("每日目标：不用接取，达到后自动完成并发放奖励。当天有效，次日重置。")
        }
        ActivityPeriod::Weekly => {
            xlqy3_shared::tr!("每周目标：不用接取，达到后自动完成并发放奖励。每周一00:00重置。")
        }
    }
}

/// Objective kind and target of a declared 活动任务 (the target is a name the
/// clients show through their name table).
pub(crate) fn decl_objective(decl: &ActivityDecl) -> (TaskObjectiveKind, &str) {
    match decl.event {
        ActivityEvent::TowerFloorClear => (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("通天塔")),
        ActivityEvent::BeastValleyRun => (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("灵兽谷")),
        ActivityEvent::WindTerraceRun => (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("御风台")),
        ActivityEvent::WeekActivity => (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("周活跃")),
        ActivityEvent::DungeonRun => (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("副本")),
        ActivityEvent::CentralEliteKill => {
            (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("华中精英"))
        }
        ActivityEvent::WorldBossKill => {
            (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("世界首领"))
        }
        ActivityEvent::MaterialDelivery => (
            TaskObjectiveKind::Item,
            decl.item.as_deref().unwrap_or_default(),
        ),
    }
}

pub(crate) fn accept_label(title: &str) -> String {
    xlqy3_shared::tr!("接取：{}", title)
}

pub(crate) fn deliver_label(material: &str, count: u32) -> String {
    xlqy3_shared::tr!("交付：{}×{}", material, count)
}

pub(crate) fn pick_label(reward: &str) -> String {
    xlqy3_shared::tr!("自选奖励：{}", reward)
}

pub(crate) fn completed_text(title: &str, granted: &str) -> String {
    xlqy3_shared::tr!("活动任务「{}」完成：{}", title, granted)
}
