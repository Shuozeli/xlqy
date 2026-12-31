//! FlatBuffers encoders for task objectives, quest-people placements,
//! NPC task marks, and dialogue portrait head paths.

use crate::compile::StringPool;
use crate::input::ValidatedObjectives;
use crate::presentation::ValidatedNpcTaskMarks;
use crate::schema::xlqy_3::script_ir as fb;

pub fn build_task_objectives<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
    objectives: &ValidatedObjectives,
) -> Vec<flatbuffers::WIPOffset<fb::TaskObjectiveStorage<'a>>> {
    objectives
        .tasks
        .iter()
        .map(|task| {
            let id_idx = pool.intern(&task.id);
            let task_type_idx = pool.intern(&task.task_type);
            let step_offs: Vec<_> = task
                .steps
                .iter()
                .map(|step| {
                    let npc_indices: Vec<u32> =
                        step.npc_names.iter().map(|n| pool.intern(n)).collect();
                    let npc_names = Some(b.create_vector(&npc_indices));
                    let requirement_text_idx = pool.intern(&step.requirement_text);
                    let description_idx = pool.intern(&step.description);
                    let reward_text_idx = pool.intern(&step.reward_text);
                    let req_offs: Vec<_> = step
                        .requirements
                        .iter()
                        .map(|r| {
                            let rid = pool.intern(&r.id);
                            let rname = pool.intern(&r.name);
                            fb::TaskRequirementStorage::create(
                                b,
                                &fb::TaskRequirementStorageArgs {
                                    id_idx: rid,
                                    name_idx: rname,
                                    required: r.required,
                                },
                            )
                        })
                        .collect();
                    let requirements = Some(b.create_vector(&req_offs));
                    fb::TaskStepStorage::create(
                        b,
                        &fb::TaskStepStorageArgs {
                            index: step.index,
                            npc_names,
                            requirement_text_idx,
                            description_idx,
                            reward_text_idx,
                            timer_seconds: step.timer_seconds,
                            requirements,
                        },
                    )
                })
                .collect();
            let steps = Some(b.create_vector(&step_offs));
            fb::TaskObjectiveStorage::create(
                b,
                &fb::TaskObjectiveStorageArgs {
                    id_idx,
                    task_type_idx,
                    completion_steps: task.completion_steps,
                    steps,
                },
            )
        })
        .collect()
}

pub fn build_quest_people_placements<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
    placements: &[(String, bool)],
) -> Vec<flatbuffers::WIPOffset<fb::QuestPersonPlacementStorage<'a>>> {
    placements
        .iter()
        .map(|(name, is_talk)| {
            let name_idx = pool.intern(name);
            fb::QuestPersonPlacementStorage::create(
                b,
                &fb::QuestPersonPlacementStorageArgs {
                    name_idx,
                    is_talk: *is_talk,
                },
            )
        })
        .collect()
}

pub fn build_npc_task_marks<'a>(
    b: &mut flatbuffers::FlatBufferBuilder<'a>,
    pool: &mut StringPool,
    marks: &ValidatedNpcTaskMarks,
) -> flatbuffers::WIPOffset<fb::NpcTaskMarkCatalogueStorage<'a>> {
    let offer_offs: Vec<_> = marks
        .offers
        .iter()
        .map(|npc| {
            let name_idx = pool.intern(&npc.name);
            let slot_offs: Vec<_> = npc
                .slots
                .iter()
                .map(|slot| {
                    let task_idx = pool.intern(&slot.task);
                    fb::MarkOfferSlotStorage::create(
                        b,
                        &fb::MarkOfferSlotStorageArgs {
                            task_idx,
                            level: slot.level,
                        },
                    )
                })
                .collect();
            let slots = Some(b.create_vector(&slot_offs));
            fb::MarkOfferNpcStorage::create(b, &fb::MarkOfferNpcStorageArgs { name_idx, slots })
        })
        .collect();
    let vip_offs: Vec<_> = marks
        .vips
        .iter()
        .map(|vip| {
            let name_idx = pool.intern(&vip.name);
            fb::MarkVipNpcStorage::create(
                b,
                &fb::MarkVipNpcStorageArgs {
                    name_idx,
                    level: vip.level,
                    flag: vip.flag,
                },
            )
        })
        .collect();
    let step_task_offs: Vec<_> = marks
        .step_npcs
        .iter()
        .map(|task| {
            let task_id_idx = pool.intern(&task.task_id);
            let step_offs: Vec<_> = task
                .steps
                .iter()
                .map(|(index, names)| {
                    let indices: Vec<u32> = names.iter().map(|n| pool.intern(n)).collect();
                    let npc_names = Some(b.create_vector(&indices));
                    fb::MarkTaskStepNpcsStorage::create(
                        b,
                        &fb::MarkTaskStepNpcsStorageArgs {
                            index: *index,
                            npc_names,
                        },
                    )
                })
                .collect();
            let steps = Some(b.create_vector(&step_offs));
            fb::MarkTaskStepsStorage::create(
                b,
                &fb::MarkTaskStepsStorageArgs {
                    task_id_idx,
                    steps,
                },
            )
        })
        .collect();
    let map_offs: Vec<_> = marks
        .map_npcs
        .iter()
        .map(|m| {
            let map_name_idx = pool.intern(&m.map_name);
            let indices: Vec<u32> = m.npc_names.iter().map(|n| pool.intern(n)).collect();
            let npc_names = Some(b.create_vector(&indices));
            fb::MarkMapNpcsStorage::create(
                b,
                &fb::MarkMapNpcsStorageArgs {
                    map_name_idx,
                    npc_names,
                },
            )
        })
        .collect();
    let offers = Some(b.create_vector(&offer_offs));
    let vips = Some(b.create_vector(&vip_offs));
    let step_npcs = Some(b.create_vector(&step_task_offs));
    let map_npcs = Some(b.create_vector(&map_offs));
    fb::NpcTaskMarkCatalogueStorage::create(
        b,
        &fb::NpcTaskMarkCatalogueStorageArgs {
            offers,
            vips,
            step_npcs,
            map_npcs,
        },
    )
}
