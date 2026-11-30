use super::AssistantNamedCount;
use crate::proto::wrapper::xlqy3::proto as p;
use flatbuffers::{FlatBufferBuilder, ForwardsUOffset, Vector, WIPOffset};

pub(crate) fn encode_names<'a>(
    builder: &mut FlatBufferBuilder<'a>,
    values: &[AssistantNamedCount],
) -> WIPOffset<Vector<'a, ForwardsUOffset<p::AssistantNamedCount<'a>>>> {
    let values: Vec<_> = values
        .iter()
        .map(|value| {
            let name = builder.create_string(&value.name);
            p::AssistantNamedCount::create(
                builder,
                &p::AssistantNamedCountArgs {
                    name: Some(name),
                    amount: value.amount,
                },
            )
        })
        .collect();
    builder.create_vector(&values)
}

pub(crate) fn decode_names(
    values: Option<Vector<'_, ForwardsUOffset<p::AssistantNamedCount<'_>>>>,
) -> Vec<AssistantNamedCount> {
    values
        .map(|values| {
            values
                .iter()
                .map(|value| AssistantNamedCount {
                    name: value.name().unwrap_or_default().to_owned(),
                    amount: value.amount(),
                })
                .collect()
        })
        .unwrap_or_default()
}
