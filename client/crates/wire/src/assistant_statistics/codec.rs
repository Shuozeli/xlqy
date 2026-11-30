use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_app::assistant_statistics::Command;
use xlqy_core::assistant::statistics::{NamedCount, Snapshot};

pub(crate) fn decode(value: p::AssistantStatisticsSnapshot<'_>) -> Snapshot {
    let names = |values: Option<
        flatbuffers::Vector<'_, flatbuffers::ForwardsUOffset<p::AssistantNamedCount<'_>>>,
    >| {
        values
            .map(|rows| {
                rows.iter()
                    .map(|row| NamedCount {
                        name: row.name().unwrap_or_default().into(),
                        amount: row.amount(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    };
    Snapshot {
        sequence: value.sequence(),
        running_ms: value.running_ms(),
        combat_ms: value.combat_ms(),
        kills: value.kills(),
        deaths: value.deaths(),
        experience: value.experience(),
        numen: value.numen(),
        pickup_attempts: value.pickup_attempts(),
        gather_attempts: value.gather_attempts(),
        mining_attempts: value.mining_attempts(),
        skinning_attempts: value.skinning_attempts(),
        named_items: names(value.named_items()),
        named_kills: names(value.named_kills()),
        named_uses: names(value.named_uses()),
    }
}

pub(crate) fn encode(command: &Command) -> Vec<u8> {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let (kind, body) = match command.clone() {
        Command::Refresh {
            client_request_id,
            run_id,
            expected_runtime_revision,
        } => (
            p::AnyC2s::C2sAssistantStatisticsRefresh,
            p::C2sAssistantStatisticsRefresh::create(
                &mut builder,
                &p::C2sAssistantStatisticsRefreshArgs {
                    client_request_id,
                    run_id,
                    expected_runtime_revision,
                },
            )
            .as_union_value(),
        ),
        Command::Clear {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_statistics_sequence,
        } => (
            p::AnyC2s::C2sAssistantStatisticsClear,
            p::C2sAssistantStatisticsClear::create(
                &mut builder,
                &p::C2sAssistantStatisticsClearArgs {
                    client_request_id,
                    run_id,
                    expected_runtime_revision,
                    expected_statistics_sequence,
                },
            )
            .as_union_value(),
        ),
        Command::Import {
            client_request_id,
            run_id,
            expected_runtime_revision,
            expected_statistics_sequence,
            statistics,
        } => {
            let statistics = encode_snapshot(&mut builder, &statistics);
            (
                p::AnyC2s::C2sAssistantStatisticsImport,
                p::C2sAssistantStatisticsImport::create(
                    &mut builder,
                    &p::C2sAssistantStatisticsImportArgs {
                        client_request_id,
                        run_id,
                        expected_runtime_revision,
                        expected_statistics_sequence,
                        statistics: Some(statistics),
                    },
                )
                .as_union_value(),
            )
        }
    };
    let root = p::C2sWrapper::create(
        &mut builder,
        &p::C2sWrapperArgs {
            msg_type: kind,
            msg: Some(body),
        },
    );
    builder.finish_size_prefixed(root, None);
    builder.finished_data().to_vec()
}

fn encode_snapshot<'a>(
    builder: &mut flatbuffers::FlatBufferBuilder<'a>,
    value: &Snapshot,
) -> flatbuffers::WIPOffset<p::AssistantStatisticsSnapshot<'a>> {
    let named_items = encode_names(builder, &value.named_items);
    let named_kills = encode_names(builder, &value.named_kills);
    let named_uses = encode_names(builder, &value.named_uses);
    p::AssistantStatisticsSnapshot::create(
        builder,
        &p::AssistantStatisticsSnapshotArgs {
            running_ms: value.running_ms,
            combat_ms: value.combat_ms,
            kills: value.kills,
            deaths: value.deaths,
            experience: value.experience,
            numen: value.numen,
            pickup_attempts: value.pickup_attempts,
            gather_attempts: value.gather_attempts,
            mining_attempts: value.mining_attempts,
            skinning_attempts: value.skinning_attempts,
            named_items: Some(named_items),
            named_kills: Some(named_kills),
            named_uses: Some(named_uses),
            ..Default::default()
        },
    )
}

fn encode_names<'a>(
    builder: &mut flatbuffers::FlatBufferBuilder<'a>,
    values: &[NamedCount],
) -> flatbuffers::WIPOffset<
    flatbuffers::Vector<'a, flatbuffers::ForwardsUOffset<p::AssistantNamedCount<'a>>>,
> {
    let mut rows = Vec::with_capacity(values.len());
    for value in values {
        let name = builder.create_string(&value.name);
        rows.push(p::AssistantNamedCount::create(
            builder,
            &p::AssistantNamedCountArgs {
                name: Some(name),
                amount: value.amount,
            },
        ));
    }
    builder.create_vector(&rows)
}
