//! Tasks and the dialogue.

use std::hash::Hash;

use serde_json::{json, Value};

use super::{
    cache::SectionCache,
    delta::{hash_of, put_if_changed, Delta},
    text::strip_color_tags,
    Input,
};
use crate::{
    details_projection as details,
    dialogue_projection::{hash_convo, project_convo},
    guide::quest_text,
    ui,
};

/// Tasks and the dialogue.
pub(super) fn update_tasks(cache: &mut SectionCache, delta: &mut Delta, input: &Input) {
    let world = input.world;
    let dialogue_state = input.dialogue_state;
    let tasks_fp = hash_of(|h| {
        world.char.level.hash(h);
        world.char.map.hash(h);
        world.quests.len().hash(h);
        for q in &world.quests {
            q.id.hash(h);
            q.revision.hash(h);
            q.status.hash(h);
            q.timer_remaining_seconds.hash(h);
            // The texts may come after the quest itself, with its revision.
            (&q.npc, &q.text, &q.description).hash(h);
            for o in &q.objectives {
                o.progress.hash(h);
                o.required.hash(h);
            }
        }
        world.task_query.len().hash(h);
        for r in &world.task_query {
            r.taken.hash(h);
        }
    });
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.tasks_fp,
        tasks_fp,
        "tasks",
        || project_tasks(world),
    );

    // Convo
    let convo_fp = hash_of(|h| hash_convo(world.convo.as_ref(), dialogue_state, h));
    put_if_changed(
        &mut cache.full,
        delta,
        &mut cache.convo_fp,
        convo_fp,
        "convo",
        || project_convo(world.convo.as_ref(), dialogue_state).unwrap_or(Value::Null),
    );
}

/// Lines of `[text, "#rrggbb" or "", link or -1]` pieces.
fn linked_runs(quest: &ui::Quest, lines: Vec<Vec<xlqy_core::wayfinding::TextRun>>) -> Value {
    let links = quest_text(quest).links();
    let piece = |run: xlqy_core::wayfinding::TextRun| {
        let color = run.color.map(|[r, g, b]| format!("#{r:02x}{g:02x}{b:02x}"));
        let link = run
            .link
            .and_then(|link| links.iter().position(|known| *known == link));
        json!([
            run.text,
            color.unwrap_or_default(),
            link.map_or(-1, |link| link as i64)
        ])
    };
    lines
        .into_iter()
        .map(|line| line.into_iter().map(piece).collect::<Vec<_>>())
        .collect::<Vec<_>>()
        .into()
}

fn project_tasks(world: &ui::WorldSnapshot) -> Value {
    let here = xlqy_core::wayfinding::places::Here {
        map: &world.char.map,
        pos: (world.char.x as f32, world.char.y as f32),
    };
    let quests: Vec<Value> = world
        .quests
        .iter()
        .enumerate()
        .map(|(idx, q)| {
            json!({
                "idx": idx,
                "id": q.id,
                "activity": q.activity,
                "revision": q.revision,
                "canGiveUp": xlqy_core::can_give_up(&q.id),
                "title": strip_color_tags(&q.title),
                "status": strip_color_tags(&q.status),
                "done": q.status == "已完成",
                "category": q.category,
                "npc": q.npc,
                // Where the texts lead: `people` get a button, every link is
                // clickable in its line (`textRuns`, `descRuns`).
                "people": quest_text(q).people().len(),
                "links": quest_text(q).links().iter().map(|link| json!({
                    "name": link.shown(),
                    "place": link.place_text(here),
                })).collect::<Vec<_>>(),
                "textRuns": linked_runs(q, quest_text(q).requirement_lines()),
                "descRuns": linked_runs(q, quest_text(q).description_lines()),
                "text": strip_color_tags(&q.text),
                "desc": strip_color_tags(&q.description),
                "rewardText": strip_color_tags(&q.reward_text),
                "timerSecs": q.timer_remaining_seconds,
                "exp": q.reward.exp,
                "gold": q.reward.gold,
                "items": q.reward.items.iter().map(|(n, c)| json!([n, c])).collect::<Vec<_>>(),
                "objectives": q.objectives.iter().map(|o| json!({
                    "target": strip_color_tags(&o.target),
                    "progress": o.progress,
                    "required": o.required,
                    "complete": o.complete,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();

    let query: Vec<Value> = world
        .task_query
        .iter()
        .enumerate()
        .map(|(idx, row)| {
            let first_dest = row.destinations.first();
            json!({
                "idx": idx,
                "npc": strip_color_tags(&row.npc),
                "task": strip_color_tags(&row.task),
                "level": row.level,
                "taken": row.taken,
                "map": first_dest.map(|d| d.map.as_str()).unwrap_or(""),
                "x": first_dest.map_or(-1, |d| d.x),
                "y": first_dest.map_or(-1, |d| d.y),
            })
        })
        .collect();

    json!({
        "quests": quests,
        "tree": details::task_tree(&world.quests),
        "query": query,
    })
}
