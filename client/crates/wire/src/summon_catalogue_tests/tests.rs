use crate::{decode_catalogue_frame, proto::wrapper::xlqy3::proto as p};
use flatbuffers::FlatBufferBuilder;

#[test]
fn catalogue_preserves_per_level_summon_identity_and_absent_legacy_field() {
    // Arrange: optional old field, and two distinct authoritative source levels.
    let mut builder = FlatBufferBuilder::new();
    let levels: Vec<_> = [None, Some("/char/召唤/001.chr"), Some("/char/召唤/003.chr")]
        .into_iter()
        .map(|chr| {
            let summon_chr = chr.map(|value| builder.create_string(value));
            p::SnapSkillLevel::create(
                &mut builder,
                &p::SnapSkillLevelArgs {
                    summon_chr,
                    ..Default::default()
                },
            )
        })
        .collect();
    let levels = builder.create_vector(&levels);
    let skill = p::SnapSkillDef::create(
        &mut builder,
        &p::SnapSkillDefArgs {
            levels: Some(levels),
            ..Default::default()
        },
    );
    let skills = builder.create_vector(&[skill]);
    let catalogue = p::S2cCatalogue::create(
        &mut builder,
        &p::S2cCatalogueArgs {
            skill_defs: Some(skills),
            ..Default::default()
        },
    );
    let frame = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cCatalogue,
            msg: Some(catalogue.as_union_value()),
        },
    );
    builder.finish_size_prefixed(frame, None);
    // Act
    let (_, skills, _, _, _) = decode_catalogue_frame(builder.finished_data()).unwrap();
    // Assert: no guessed CHR for an old catalogue, exact source identities otherwise.
    assert_eq!(
        skills[0]
            .levels
            .iter()
            .map(|level| level.summon_chr.as_str())
            .collect::<Vec<_>>(),
        ["", "/char/召唤/001.chr", "/char/召唤/003.chr"]
    );
}
