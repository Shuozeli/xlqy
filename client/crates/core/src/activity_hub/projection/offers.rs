//! The special offers of the day.

use super::*;

/// One declared special activity offer shown in the glass 「专项任务大厅」.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpecialOfferRow {
    pub key: &'static str,
    pub title: &'static str,
    pub period_tag: &'static str,
    pub goal: &'static str,
    pub reward: &'static str,
    pub accepted: bool,
    pub completed: bool,
    pub progress: u32,
    pub required: u32,
    pub task_id: String,
    pub revision: u64,
}

pub(super) fn project_special_offers(active: &[ActivityQuestRow]) -> Vec<SpecialOfferRow> {
    let defs: [(&'static str, &'static str, &'static str, &'static str, &'static str, u32); 4] = [
        (
            "daily/tower",
            crate::tr!("每日通天塔"),
            crate::tr!("每日"),
            crate::tr!("通关通天塔 1 层"),
            crate::tr!("属性宝石×1 · 钱1万 · 元神30"),
            1,
        ),
        (
            "daily/beast_valley",
            crate::tr!("每日灵兽谷"),
            crate::tr!("每日"),
            crate::tr!("通关灵兽谷 1 次"),
            crate::tr!("属性宝石×1 · 钱1万 · 元神30"),
            1,
        ),
        (
            "daily/wind_terrace",
            crate::tr!("每日御风台"),
            crate::tr!("每日"),
            crate::tr!("通关御风台 1 次"),
            crate::tr!("属性宝石×1 · 钱1万 · 元神30"),
            1,
        ),
        (
            "weekly/active",
            crate::tr!("每周活跃"),
            crate::tr!("每周"),
            crate::tr!("本周活跃度达到 300 点"),
            crate::tr!("钱3万 · 元神100"),
            300,
        ),
    ];
    defs.into_iter()
        .map(|(key, title, period_tag, goal, reward, default_req)| {
            let full_id = format!("activity:{key}");
            if let Some(q) = active.iter().find(|q| q.id == full_id) {
                SpecialOfferRow {
                    key,
                    title,
                    period_tag,
                    goal,
                    reward,
                    accepted: true,
                    completed: q.completed,
                    progress: q.progress,
                    required: q.required,
                    task_id: q.id.clone(),
                    revision: q.revision,
                }
            } else {
                SpecialOfferRow {
                    key,
                    title,
                    period_tag,
                    goal,
                    reward,
                    accepted: false,
                    completed: false,
                    progress: 0,
                    required: default_req,
                    task_id: full_id,
                    revision: 0,
                }
            }
        })
        .collect()
}
