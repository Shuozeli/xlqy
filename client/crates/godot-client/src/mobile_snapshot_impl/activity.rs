//! Activities.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    text::strip_color_tags,
    Input,
};
use crate::ui;

/// Activities.
pub(super) fn update_activity(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let ui_rev = input.ui_rev;
    let world = input.world;
    let model = input.model;
    let grid = input.grid;
    let activity_fp = hash_of(|h| {
        ui_rev.hash(h);
        world.char.level.hash(h);
        let badges = xlqy_core::activity_hub::badges(model, world);
        badges.daily_points.hash(h);
        badges.unsigned_today.hash(h);
        badges.claimable_season_levels.hash(h);
        crate::daily_projection::hash_view(model, world, h);
        grid.npc_placements.len().hash(h);
        world.quests.len().hash(h);
        for q in &world.quests {
            if q.activity {
                q.id.hash(h);
                q.revision.hash(h);
                for o in &q.objectives {
                    o.progress.hash(h);
                }
            }
        }
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.activity_fp,
        activity_fp,
        "activity",
        || project_activity(model, world, &grid.npc_placements),
    );
    // The HUD shows this number without the rest of the section.
    let badge = json!(xlqy_core::activity_hub::badges(model, world)
        .count_for(xlqy_core::activity_shortcuts::ActivityShortcut::Main));
    if cache.full.get("activityBadge") != Some(&badge) {
        cache.full.insert("activityBadge".into(), badge.clone());
        delta.insert("activityBadge".into(), badge);
    }
}

fn project_activity(
    model: &ui::UiModel,
    world: &ui::WorldSnapshot,
    placements: &[xlqy_core::MapNpcPlacement],
) -> Value {
    let badges = xlqy_core::activity_hub::badges(model, world);
    let hub = xlqy_core::activity_hub::project_hub(model, world);
    let guides = xlqy_core::activity_hub::guide_entries();
    let w = &hub.welfare;

    let chests: Vec<Value> = (0..5u8)
        .map(|idx| {
            let ch = w.chests.get(usize::from(idx));
            json!({
                "tier": ch.map_or(idx, |c| c.tier),
                "pointsRequired": ch.map_or(u16::from(idx + 1) * 20, |c| c.points_required),
                "claimed": ch.is_some_and(|c| c.claimed),
                "claimable": ch.is_some_and(|c| c.claimable && !c.claimed),
                "contents": ch.map(|c| c.contents.as_str()).unwrap_or(""),
            })
        })
        .collect();

    let weekly_chests: Vec<Value> = [300u16, 500, 700]
        .into_iter()
        .enumerate()
        .map(|(idx, def_req)| {
            let ch = w.weekly_chests.get(idx);
            json!({
                "tier": ch.map_or(idx as u8, |c| c.tier),
                "pointsRequired": ch.map_or(def_req, |c| c.points_required),
                "claimed": ch.is_some_and(|c| c.claimed),
                "claimable": ch.is_some_and(|c| c.claimable && !c.claimed),
                "contents": ch.map(|c| c.contents.as_str()).unwrap_or(""),
            })
        })
        .collect();

    let milestones: Vec<Value> = [7u8, 14, 21, 28]
        .into_iter()
        .enumerate()
        .map(|(idx, def_days)| {
            let m = w.sign_milestones.get(idx);
            let days = m.map_or(def_days, |v| v.days);
            let signed_count = w.sign_mask.count_ones() as u8;
            json!({
                "days": days,
                "reached": m.map_or(signed_count >= days, |v| v.reached),
                "contents": m.map(|v| v.contents.as_str()).unwrap_or(""),
            })
        })
        .collect();

    json!({
        "activeTab": crate::daily_projection::active_tab(model),
        "daily": crate::daily_projection::project(model, world, placements),
        "badge": badges.count_for(xlqy_core::activity_shortcuts::ActivityShortcut::Main),
        "points": badges.daily_points,
        "pointsCap": badges.daily_points_cap,
        "unsignedToday": badges.unsigned_today,
        "notice": hub.notice,
        "chests": chests,
        "cycleDone": hub.afk.cycle_done_today,
        "cycleMax": hub.afk.cycle_max.max(10),
        "offlineEnabled": hub.afk.offline_enabled,
        "commissions": hub.commissions.iter().map(|c| json!({
            "idx": c.index,
            "isGather": c.is_gather,
            "target": c.target,
            "map": c.map,
            "progress": c.progress,
            "required": c.required,
            "accepted": c.accepted,
            "completed": c.completed,
            "reward": c.reward,
        })).collect::<Vec<_>>(),
        "quests": hub.activity_quests.iter().map(|q| json!({
            "id": q.id,
            "revision": q.revision,
            "canGiveUp": xlqy_core::can_give_up(&q.id),
            "title": strip_color_tags(&q.title),
            "status": strip_color_tags(&q.status),
            "completed": q.completed,
            "location": q.location,
            "reward": strip_color_tags(&q.reward_text),
            "progress": q.progress,
            "required": q.required,
        })).collect::<Vec<_>>(),
        "welfare": {
            "signedToday": w.signed_today,
            "signToday": w.sign_today,
            "signMonthDays": w.sign_month_days.clamp(28, 31),
            "signMask": w.sign_mask,
            "signedCount": w.sign_mask.count_ones(),
            "signDailyContents": w.sign_daily_contents,
            "milestones": milestones,
            "accountClaimers": w.account_claimers,
            "accountClaimersMax": w.account_claimers_max.max(2),
            "atLevelCap": w.at_level_cap,
            "expPerNumen": w.exp_per_numen,
        },
        "weekly": {
            "weekPoints": w.week_points,
            "chests": weekly_chests,
            "seasonName": if w.season_name.is_empty() { "第一赛季" } else { w.season_name.as_str() },
            "seasonLevel": w.season_level,
            "seasonLevelMax": w.season_level_max.max(50),
            "seasonMilestones": xlqy_core::activity_hub::season_milestones(w).iter().map(|m| json!({
                "level": m.level,
                "contents": m.contents,
                "reached": m.reached,
                "claimed": m.claimed,
            })).collect::<Vec<_>>(),
            "claimableSeasonLevels": badges.claimable_season_levels,
            "achievements": w.achievements.iter().map(|a| json!({
                "id": a.id,
                "name": a.name,
                "desc": a.description,
                "progress": a.progress,
                "target": a.target,
                "achieved": a.achieved,
                "claimed": a.claimed,
                "contents": a.contents,
            })).collect::<Vec<_>>(),
        },
        "dungeon": {
            "towerTopFloor": w.tower_top_floor,
            "trialDifficulty": hub.trial_difficulty,
            "trials": w.trials.iter().map(|t| json!({
                "id": t.id,
                "name": t.name,
                "topGradeContents": t.top_grade_contents,
                "choiceLabels": t.choice_labels(),
                "rewardLine": t.reward_line(),
            })).collect::<Vec<_>>(),
        },
        "calendar": hub.calendar.iter().map(|c| json!({
            "name": c.name,
            "place": c.place,
            "hours": c.hours,
            "sundayOnly": c.sunday_only,
            "statusLabel": c.status.label(),
        })).collect::<Vec<_>>(),
        "guideEntry": hub.guide_entry,
        "guides": guides.iter().enumerate().map(|(idx, g)| json!({
            "idx": idx,
            "id": g.id,
            "title": g.title,
            "summary": g.summary,
            "sections": g.sections.iter().map(|sec| json!({
                "heading": sec.heading,
                "lines": sec.lines,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
    })
}
