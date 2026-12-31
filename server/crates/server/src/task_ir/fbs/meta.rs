//! Zero-JSON FlatBuffers decoders for embedded task metadata in `scripts.fbs`:
//! task objectives, quest-people placements, NPC task marks, and dialogue
//! portrait head paths.

use super::decode::pool_str;
use super::schema::xlqy_3::script_ir as fb;
use super::SCRIPT_IR_FBS_SCHEMA_VERSION;
use anyhow::{anyhow, ensure, Result};
use std::collections::{HashMap, HashSet};

pub(crate) struct DecodedTaskRequirement {
    pub id: String,
    pub name: String,
    pub required: u32,
}

pub(crate) struct DecodedTaskStep {
    pub index: i32,
    pub npc_names: Vec<String>,
    pub requirement_text: String,
    pub description: String,
    pub reward_text: String,
    pub timer_seconds: u32,
    pub requirements: Vec<DecodedTaskRequirement>,
}

pub(crate) struct DecodedTaskObjective {
    pub id: String,
    pub task_type: String,
    pub completion_steps: i32,
    pub steps: Vec<DecodedTaskStep>,
}

pub(crate) struct DecodedTaskObjectives {
    pub tasks: Vec<DecodedTaskObjective>,
    pub quest_people: Vec<(String, bool)>,
    pub step_count: usize,
    pub requirement_count: usize,
}

pub(crate) struct DecodedNpcTaskMarks {
    pub offers: HashMap<String, Vec<(String, i32)>>,
    pub vips: HashMap<String, (i32, bool)>,
    pub step_npcs: HashMap<String, HashMap<i32, Vec<String>>>,
    pub map_npcs: HashMap<String, Vec<String>>,
}

fn verify_root(
    bytes: &[u8],
) -> Result<(
    fb::ScriptCatalogueStorage<'_>,
    flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<&'_ str>>,
)> {
    let root = flatbuffers::size_prefixed_root::<fb::ScriptCatalogueStorage>(bytes)
        .map_err(|err| anyhow!("verify compiled script IR FlatBuffer: {err}"))?;
    ensure!(
        root.schema_version() == SCRIPT_IR_FBS_SCHEMA_VERSION,
        "unsupported compiled script IR schema version {}",
        root.schema_version()
    );
    let pool = root
        .strings()
        .ok_or_else(|| anyhow!("compiled script IR missing string pool"))?;
    ensure!(
        !pool.is_empty() && pool.get(0).is_empty(),
        "compiled script IR string pool index 0 must be empty string"
    );
    Ok((root, pool))
}

pub(super) fn decode_dialogue_head_paths_from_root<'a>(
    pool: &flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<&'a str>>,
    root: fb::ScriptCatalogueStorage<'a>,
) -> Result<HashSet<String>> {
    let mut paths = HashSet::new();
    let Some(indices) = root.dialogue_head_paths() else {
        return Ok(paths);
    };
    paths.reserve(indices.len());
    for idx in indices.iter() {
        paths.insert(pool_str(pool, idx)?.to_owned());
    }
    Ok(paths)
}

#[cfg(test)]
pub(crate) fn decode_dialogue_head_paths(bytes: &[u8]) -> Result<HashSet<String>> {
    let (root, pool) = verify_root(bytes)?;
    decode_dialogue_head_paths_from_root(&pool, root)
}

pub(crate) fn decode_task_objectives(bytes: &[u8]) -> Result<DecodedTaskObjectives> {
    let (root, pool) = verify_root(bytes)?;
    let audit = root
        .audit()
        .ok_or_else(|| anyhow!("compiled script IR missing audit summary"))?;
    let fb_tasks = root
        .task_objectives()
        .ok_or_else(|| anyhow!("compiled script IR missing task_objectives table"))?;
    let mut tasks = Vec::with_capacity(fb_tasks.len());
    let mut step_count = 0usize;
    let mut requirement_count = 0usize;

    for t in fb_tasks.iter() {
        let id = pool_str(&pool, t.id_idx())?.to_owned();
        let task_type = pool_str(&pool, t.task_type_idx())?.to_owned();
        let mut steps = Vec::new();
        if let Some(fb_steps) = t.steps() {
            steps.reserve(fb_steps.len());
            step_count += fb_steps.len();
            for s in fb_steps.iter() {
                let mut npc_names = Vec::new();
                if let Some(fb_npcs) = s.npc_names() {
                    npc_names.reserve(fb_npcs.len());
                    for idx in fb_npcs.iter() {
                        npc_names.push(pool_str(&pool, idx)?.to_owned());
                    }
                }
                let mut requirements = Vec::new();
                if let Some(fb_reqs) = s.requirements() {
                    requirements.reserve(fb_reqs.len());
                    for r in fb_reqs.iter() {
                        let req_id = pool_str(&pool, r.id_idx())?.to_owned();
                        let req_name = pool_str(&pool, r.name_idx())?.to_owned();
                        ensure!(
                            !req_id.is_empty() && !req_name.is_empty() && r.required() != 0,
                            "invalid compiled task objective requirement in {} step {}",
                            id,
                            s.index()
                        );
                        requirements.push(DecodedTaskRequirement {
                            id: req_id,
                            name: req_name,
                            required: r.required(),
                        });
                        requirement_count += 1;
                    }
                }
                steps.push(DecodedTaskStep {
                    index: s.index(),
                    npc_names,
                    requirement_text: pool_str(&pool, s.requirement_text_idx())?.to_owned(),
                    description: pool_str(&pool, s.description_idx())?.to_owned(),
                    reward_text: pool_str(&pool, s.reward_text_idx())?.to_owned(),
                    timer_seconds: s.timer_seconds(),
                    requirements,
                });
            }
        }
        tasks.push(DecodedTaskObjective {
            id,
            task_type,
            completion_steps: t.completion_steps(),
            steps,
        });
    }
    ensure!(
        tasks.len() == audit.task_objective_count() as usize
            && step_count == audit.task_objective_step_count() as usize
            && requirement_count == audit.task_objective_requirement_count() as usize,
        "compiled task objectives counts do not match audit summary"
    );

    let mut quest_people = Vec::new();
    if let Some(fb_people) = root.quest_people_placements() {
        quest_people.reserve(fb_people.len());
        for p in fb_people.iter() {
            quest_people.push((pool_str(&pool, p.name_idx())?.to_owned(), p.is_talk()));
        }
    }

    Ok(DecodedTaskObjectives {
        tasks,
        quest_people,
        step_count,
        requirement_count,
    })
}

pub(crate) fn decode_npc_task_marks(bytes: &[u8]) -> Result<DecodedNpcTaskMarks> {
    let (root, pool) = verify_root(bytes)?;
    let fb_marks = root
        .npc_task_marks()
        .ok_or_else(|| anyhow!("compiled script IR missing npc_task_marks table"))?;

    let mut offers = HashMap::new();
    if let Some(fb_offers) = fb_marks.offers() {
        offers.reserve(fb_offers.len());
        for npc in fb_offers.iter() {
            let name = pool_str(&pool, npc.name_idx())?.to_owned();
            ensure!(!name.trim().is_empty(), "TaskNPC section without a name");
            let mut slots = Vec::new();
            if let Some(fb_slots) = npc.slots() {
                slots.reserve(fb_slots.len());
                for slot in fb_slots.iter() {
                    ensure!(slot.level() >= 0, "TaskNPC slot with a negative level");
                    slots.push((pool_str(&pool, slot.task_idx())?.to_owned(), slot.level()));
                }
            }
            ensure!(
                offers.insert(name.clone(), slots).is_none(),
                "duplicate TaskNPC section '{name}'"
            );
        }
    }

    let mut vips = HashMap::new();
    if let Some(fb_vips) = fb_marks.vips() {
        vips.reserve(fb_vips.len());
        for vip in fb_vips.iter() {
            let name = pool_str(&pool, vip.name_idx())?.to_owned();
            ensure!(!name.trim().is_empty(), "VIP section without a name");
            ensure!(
                vips.insert(name.clone(), (vip.level(), vip.flag()))
                    .is_none(),
                "duplicate VIP section '{name}'"
            );
        }
    }

    let mut step_npcs = HashMap::new();
    if let Some(fb_tasks) = fb_marks.step_npcs() {
        step_npcs.reserve(fb_tasks.len());
        for task in fb_tasks.iter() {
            let id = pool_str(&pool, task.task_id_idx())?.to_owned();
            ensure!(!id.trim().is_empty(), "task without an id");
            let mut steps = HashMap::new();
            if let Some(fb_steps) = task.steps() {
                steps.reserve(fb_steps.len());
                for step in fb_steps.iter() {
                    let mut names = Vec::new();
                    if let Some(fb_names) = step.npc_names() {
                        names.reserve(fb_names.len());
                        for idx in fb_names.iter() {
                            names.push(pool_str(&pool, idx)?.to_owned());
                        }
                    }
                    ensure!(
                        steps.insert(step.index(), names).is_none(),
                        "task '{id}' repeats step {}",
                        step.index()
                    );
                }
            }
            ensure!(
                step_npcs.insert(id.clone(), steps).is_none(),
                "duplicate task '{id}'"
            );
        }
    }

    let mut map_npcs = HashMap::new();
    if let Some(fb_maps) = fb_marks.map_npcs() {
        map_npcs.reserve(fb_maps.len());
        for map in fb_maps.iter() {
            let name = pool_str(&pool, map.map_name_idx())?.to_owned();
            ensure!(!name.trim().is_empty(), "map without a name");
            let mut names = Vec::new();
            if let Some(fb_names) = map.npc_names() {
                names.reserve(fb_names.len());
                for idx in fb_names.iter() {
                    names.push(pool_str(&pool, idx)?.to_owned());
                }
            }
            ensure!(
                map_npcs.insert(name.clone(), names).is_none(),
                "duplicate map '{name}'"
            );
        }
    }

    ensure!(
        !offers.is_empty() && !map_npcs.is_empty(),
        "NPC task mark tables are empty"
    );

    Ok(DecodedNpcTaskMarks {
        offers,
        vips,
        step_npcs,
        map_npcs,
    })
}
