//! Team application prompt decoding and its appended control kinds.

use super::*;
use flatbuffers::FlatBufferBuilder;

#[test]
fn team_application_is_a_typed_prompt_and_respects_the_source_block_list() {
    // Arrange
    let mut builder = FlatBufferBuilder::new();
    let applicant = builder.create_string("申请人甲");
    let application = p::S2cTeamApplication::create(
        &mut builder,
        &p::S2cTeamApplicationArgs {
            applicant: Some(applicant),
            active: true,
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cTeamApplication,
            msg: Some(application.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    let opened = decode_s2c(builder.finished_data());
    let mut world = WorldSnapshot::default();

    // Act
    assert!(apply_s2c_to_world(&mut world, &opened));

    // Assert
    assert_eq!(
        world.pending_team_applications,
        [TeamApplication {
            applicant: "申请人甲".into(),
        }]
    );

    // Arrange / Act: source Team.cpp suppresses the manual prompt for a
    // blocked applicant. The server-side assistant consumes it earlier.
    world.pending_team_applications.clear();
    world.blocked.push(FriendRow {
        name: "申请人甲".into(),
        ..Default::default()
    });
    assert!(apply_s2c_to_world(&mut world, &opened));

    // Assert
    assert!(world.pending_team_applications.is_empty());
}

#[test]
fn team_application_commands_use_appended_typed_control_kinds() {
    // Arrange
    let cases = [
        (
            xlqy_app::TeamCommand::Apply {
                leader: "队长甲".into(),
            },
            p::TeamControlKind::Apply,
            "队长甲",
        ),
        (
            xlqy_app::TeamCommand::AcceptApplication {
                applicant: "申请人甲".into(),
            },
            p::TeamControlKind::AcceptApplication,
            "申请人甲",
        ),
        (
            xlqy_app::TeamCommand::RejectApplication {
                applicant: "申请人乙".into(),
            },
            p::TeamControlKind::RejectApplication,
            "申请人乙",
        ),
    ];

    for (command, expected_kind, expected_target) in cases {
        // Act
        let bytes = encode_team_command(&command);
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes)
            .expect("typed team application command");
        let control = wrapper
            .msg_as_c2s_team_control()
            .expect("C2sTeamControl payload");

        // Assert
        assert_eq!(control.kind(), expected_kind);
        assert_eq!(control.target(), Some(expected_target));
        assert_eq!(control.mode(), 0);
    }
}
