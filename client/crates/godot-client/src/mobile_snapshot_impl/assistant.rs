//! The assistant.

use crate::view_json::with;
use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    bag::project_item,
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    text::strip_color_tags,
    Input,
};
use crate::{details_projection::hash_items, ui};

/// The assistant.
pub(super) fn update_assistant(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let ui_rev = input.ui_rev;
    let asst_stamp = input.asst_stamp;
    let active_sheet = input.active_sheet;
    let world = input.world;
    let model = input.model;
    let assistant_fp = hash_of(|h| {
        asst_stamp.hash(h);
        ui_rev.hash(h);
        world.char.map.hash(h);
        world.quick_skill_ids.hash(h);
        {
            let av = crate::runtime::inbox::ASSISTANT_SERVER_VIEW.lock().unwrap();
            crate::assistant_projection::hash_run(&av, h);
            av.config_editor.saving.hash(h);
            av.config_editor.conflict.hash(h);
            av.config_editor.feedback.hash(h);
            av.statistics_ready.hash(h);
            av.statistics.sequence.hash(h);
            av.statistics.kills.hash(h);
            av.statistics.numen.hash(h);
            av.statistics.experience.hash(h);
            av.statistics.named_items.len().hash(h);
        }
        if active_sheet == "assistant" {
            world.entities.len().hash(h);
            hash_items(h, &world.bag);
            world.quests.len().hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.assistant_fp,
        assistant_fp,
        "assistant",
        || {
            let assistant_view = crate::runtime::inbox::ASSISTANT_SERVER_VIEW
                .lock()
                .unwrap()
                .clone();
            project_assistant(model, world, &assistant_view)
        },
    );
}

fn project_assistant(
    model: &ui::UiModel,
    world: &ui::WorldSnapshot,
    server: &crate::assistant::AssistantServerStatus,
) -> Value {
    use xlqy_core::assistant::{
        filters::Kind as FilterKind, medicine::Resource as MedRes, AssistantQuickSlot,
    };

    let ed = &server.config_editor;
    let init = ed.initialized;
    let auto_attack = if init {
        ed.activity_enabled(4)
    } else {
        model.assistant.config.auto_attack
    };
    let auto_pickup = if init {
        ed.activity_enabled(0)
    } else {
        model.assistant.config.auto_pickup
    };
    let auto_gather = if init {
        ed.activity_enabled(2)
    } else {
        model.assistant.config.auto_gather
    };
    let auto_dig = if init {
        ed.activity_enabled(3)
    } else {
        model.assistant.config.auto_dig
    };
    let auto_peel = if init {
        ed.activity_enabled(1)
    } else {
        model.assistant.config.auto_peel
    };
    let auto_eat = if init {
        ed.draft.medicine.enabled
    } else {
        model.assistant.config.auto_eat
    };
    let auto_sit = if init {
        ed.draft.meditation.enabled
    } else {
        model.assistant.config.auto_sit
    };
    let auto_escape = if init {
        ed.draft.escape.enabled
    } else {
        model.assistant.config.auto_escape
    };

    let map_skill_rows = |support: bool, count: usize| -> Vec<Value> {
        let slots = if support {
            &ed.draft.support_skills
        } else {
            &ed.draft.attack_skills
        };
        (0..count)
            .map(|idx| {
                let slot = slots.get(idx);
                let default_q = AssistantQuickSlot::ALL[idx + if support { 6 } else { 0 }];
                let key = match slot {
                    None => Some(default_q),
                    Some(s) => s.quick_slot.and_then(AssistantQuickSlot::from_index),
                };
                let enabled = slot.is_some_and(|s| {
                    !s.disabled && s.quick_slot.is_some() && s.skill_id.is_empty()
                });
                let secs = slot.map_or(if support { 30 } else { 3 }, |s| {
                    (s.min_interval_ms / 1000).max(1)
                });
                json!({
                    "idx": idx,
                    "enabled": enabled,
                    "quickSlot": key.map_or(default_q.index() as i32, |k| k.index() as i32),
                    "label": key.map_or("未配置", |k| k.label()),
                    "intervalSec": secs,
                })
            })
            .collect()
    };

    let fv = ed.filter_view();
    let map_filter = |kind: FilterKind| -> Value {
        let cfg = fv.config.get(kind);
        json!({
            "enabled": cfg.enabled,
            "text": cfg.lines.join("\n"),
        })
    };

    let med_rows: Vec<Value> = [
        (MedRes::Life, "life", "生命", 0usize),
        (MedRes::Thew, "thew", "体力", 1usize),
        (MedRes::Mana, "mana", "法力", 2usize),
        (MedRes::PetLife, "pet", "宠血", 3usize),
    ]
    .into_iter()
    .map(|(res, key, label, ci)| {
        let rule = ed.draft.medicine.rule(res);
        json!({
            "key": key,
            "label": label,
            "enabled": rule.enabled,
            "threshold": rule.threshold_percent,
            "itemName": rule.item_name,
            "intervalSec": rule.interval_seconds,
            "choices": model.assistant.medicine_choices.get(ci).cloned().unwrap_or_default(),
        })
    })
    .collect();

    let sit = &ed.draft.meditation;
    let sit_rows: Vec<Value> = [
        ("life", "生命", &sit.life),
        ("thew", "体力", &sit.thew),
        ("mana", "法力", &sit.mana),
        ("pet", "宠血", &sit.pet_life),
    ]
    .into_iter()
    .map(|(key, label, rule)| {
        json!({
            "key": key,
            "label": label,
            "enabled": rule.enabled,
            "threshold": rule.threshold_percent,
        })
    })
    .collect();

    let items_view = xlqy_core::assistant::items::project_items(&model.assistant.items, world);
    let tasks_view = xlqy_core::assistant::tasks::project_tasks(&model.assistant.tasks, world);
    let exchanging = matches!(server.phase, crate::assistant::AssistantPhase::Exchanging);
    let run = crate::assistant_projection::run_control(server);

    json!({
        "synchronized": server.synchronized && init,
        "running": server.shown_running(),
        "waits": crate::assistant_projection::waits(&server.notes),
        "canRun": run.enabled,
        "runReason": run.reason,
        "stopReason": run.stopped,
        "runCheckboxChecked": server.run_checkbox_checked,
        "exchanging": exchanging,
        "exchangeKind": model.assistant.runtime.exchange_kind.wire(),
        "exchangeLabel": model.assistant.runtime.exchange_kind.label(),
        "learningDiscipline": model.assistant.runtime.learning_discipline as u8,
        "phase": server.phase.label(),
        "phaseRaw": format!("{:?}", server.phase),
        // 显示血量数字 is a draft of the window, not of the editor.
        "dirty": ed.dirty
            || model.assistant.window.show_life_draft
                .is_some_and(|shown| shown != model.assistant.config.show_life),
        "saving": ed.saving,
        "conflict": ed.conflict,
        "feedback": ed.feedback,
        "kills": model.assistant.runtime.kills,
        "targetName": model.assistant.runtime.target_name,
        "autoAttack": auto_attack,
        "autoPickup": auto_pickup,
        "autoEat": auto_eat,
        "autoSit": auto_sit,
        "autoGather": auto_gather,
        "autoDig": auto_dig,
        "autoPeel": auto_peel,
        "autoEscape": auto_escape,
        "escapeGreen": ed.draft.escape.green,
        "escapeBlue": ed.draft.escape.blue,
        "escapePurple": ed.draft.escape.purple,
        "escapeGold": ed.draft.escape.gold,
        "autoTeam": ed.draft.auto_team,
        "autoMount": ed.draft.auto_mount,
        "autoOpenPackage": ed.draft.auto_open_package,
        "autoRepair": ed.draft.auto_repair,
        "autoCapture": ed.draft.auto_capture,
        "autoOpenTreasure": ed.draft.auto_open_treasure,
        "autoChat": ed.draft.chat.enabled,
        "showLife": xlqy_core::assistant::project_assistant(&model.assistant).show_life,
        "chatLines": ed.draft.chat.lines.join("\n"),
        "chatInterval": ed.draft.chat.interval_seconds,
        "chatChannel": ed.draft.chat.channel,
        "attackSkills": map_skill_rows(false, 6),
        "supportSkills": map_skill_rows(true, 4),
        "filters": {
            "combat": map_filter(FilterKind::Combat),
            "pickup": map_filter(FilterKind::Pickup),
            "gather": map_filter(FilterKind::Gather),
            "mine": map_filter(FilterKind::Mine),
        },
        "attackGrades": xlqy_core::assistant::filters::MONSTER_GRADES
            .iter()
            .map(|(grade, name)| json!({
                "grade": grade,
                "label": name,
                "on": fv.config.attacks_grade(*grade),
            }))
            .collect::<Vec<_>>(),
        "legacyFilters": fv.legacy.iter().map(|g| json!({
            "activity": g.activity,
            "title": g.title,
            "details": g.details,
        })).collect::<Vec<_>>(),
        "nearby": {
            "combat": crate::assistant_commands::nearby_names(world, FilterKind::Combat),
            "pickup": crate::assistant_commands::nearby_names(world, FilterKind::Pickup),
            "gather": crate::assistant_commands::nearby_names(world, FilterKind::Gather),
            "mine": crate::assistant_commands::nearby_names(world, FilterKind::Mine),
        },
        "medicine": med_rows,
        "meditation": sit_rows,
        "efficiency": {
            "enabled": ed.draft.efficiency.enabled,
            "interval": ed.draft.efficiency.interval_seconds,
        },
        "items": {
            "container": items_view.container as u8,
            "canActivate": crate::assistant_projection::can_activate(items_view.container),
            "shop": items_view.selected_shop as u8,
            "shops": xlqy_core::assistant::items::AssistantShop::ALL
                .iter()
                .map(|shop| shop.title())
                .collect::<Vec<_>>(),
            "feedback": items_view.feedback,
            "rows": items_view.rows.iter().enumerate().map(|(idx, r)| {
                with(project_item(world, &r.selection.item), json!({
                    "idx": idx,
                    "columns": crate::assistant_projection::item_columns(&r.columns),
                    "selected": r.selected,
                }))
            }).collect::<Vec<_>>(),
        },
        "tasks": {
            "listedMap": tasks_view.listed_map,
            "canRefresh": tasks_view.can_refresh,
            "selectedNpc": tasks_view.selected,
            "feedback": tasks_view.feedback,
            "npcs": tasks_view.npc_names,
            "rows": tasks_view.rows.iter().map(|r| json!({
                "name": strip_color_tags(&r.name),
                "level": r.level,
                "npc": strip_color_tags(&r.npc),
                "completed": r.completed,
            })).collect::<Vec<_>>(),
        },
        "statsHourly": crate::assistant_projection::hourly_lines(&server.statistics),
        "statsKills": server.statistics.kills,
        "statsExp": server.statistics.experience,
        "statsNumen": server.statistics.numen,
        "statsDeaths": server.statistics.deaths,
        "statsPickups": server.statistics.pickup_attempts,
        "statsGathers": server.statistics.gather_attempts,
        "statsMines": server.statistics.mining_attempts,
        "statsSkins": server.statistics.skinning_attempts,
        "statsRunningSec": server.statistics.running_ms / 1_000,
        "statsCombatSec": server.statistics.combat_ms / 1_000,
        "namedItems": server.statistics.named_items.iter().map(|n| json!({ "name": n.name, "amount": n.amount })).collect::<Vec<_>>(),
        "namedKills": server.statistics.named_kills.iter().map(|n| json!({ "name": n.name, "amount": n.amount })).collect::<Vec<_>>(),
        "namedUses": server.statistics.named_uses.iter().map(|n| json!({ "name": n.name, "amount": n.amount })).collect::<Vec<_>>(),
    })
}
