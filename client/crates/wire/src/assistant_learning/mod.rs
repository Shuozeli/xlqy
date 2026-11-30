use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::FlatBufferBuilder;
use xlqy_core::assistant::basic::LearningDiscipline;

pub fn encode(discipline: LearningDiscipline) -> Vec<u8> {
    let mut builder = FlatBufferBuilder::new();
    let empty = builder.create_string("");
    let message = p::C2sSkillCommand::create(
        &mut builder,
        &p::C2sSkillCommandArgs {
            kind: p::SkillCommandKind::AssistantLearning,
            skill_id: Some(empty),
            slot: discipline.wire(),
        },
    );
    super::decode::finish_c2s(
        builder,
        p::AnyC2s::C2sSkillCommand,
        message.as_union_value(),
    )
}

#[cfg(test)]
mod tests;
