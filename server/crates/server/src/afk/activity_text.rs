//! Player-visible text of the 活动任务 rows (task log title, requirement,
//! description, objective). Chinese templates wrapped in `tr!`; English
//! sessions get them through the task-snapshot localizer, which renders the
//! templates with glossary names for the map/monster/item arguments.

use xlqy3_shared::afk::{Commission, CommissionKind};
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
    xlqy3_shared::tr!(
        "活动大使的每日委托：到数后自动完成并发放奖励，另加10点活跃度。当天有效，次日重置。"
    )
}

pub(crate) fn decl_title(decl: &ActivityDecl) -> &'static str {
    match decl.event {
        ActivityEvent::TowerFloorClear => xlqy3_shared::tr!("每日通天塔"),
        ActivityEvent::BeastValleyRun => xlqy3_shared::tr!("每日灵兽谷"),
        ActivityEvent::WindTerraceRun => xlqy3_shared::tr!("每日御风台"),
        ActivityEvent::WeekActivity => xlqy3_shared::tr!("本周活跃目标"),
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
    }
}

pub(crate) fn decl_description(decl: &ActivityDecl) -> &'static str {
    match decl.period {
        ActivityPeriod::Daily => {
            xlqy3_shared::tr!("活动大使的每日目标：达到后自动完成并发放奖励。当天有效，次日重置。")
        }
        ActivityPeriod::Weekly => {
            xlqy3_shared::tr!("活动大使的每周目标：达到后自动完成并发放奖励。每周一00:00重置。")
        }
    }
}

/// Objective kind and target of a declared 活动任务 (the target is a name the
/// clients show through their name table).
pub(crate) fn decl_objective(decl: &ActivityDecl) -> (TaskObjectiveKind, &'static str) {
    match decl.event {
        ActivityEvent::TowerFloorClear => {
            (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("通天塔"))
        }
        ActivityEvent::BeastValleyRun => (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("灵兽谷")),
        ActivityEvent::WindTerraceRun => (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("御风台")),
        ActivityEvent::WeekActivity => (TaskObjectiveKind::Scripted, xlqy3_shared::tr!("周活跃")),
    }
}

pub(crate) fn accept_label(title: &str) -> String {
    xlqy3_shared::tr!("接取：{}", title)
}

pub(crate) fn accepted_text(title: &str) -> String {
    xlqy3_shared::tr!("已接取「{}」，已加入任务日志（活动任务）。", title)
}

pub(crate) fn completed_text(title: &str, granted: &str) -> String {
    xlqy3_shared::tr!("活动任务「{}」完成：{}", title, granted)
}
