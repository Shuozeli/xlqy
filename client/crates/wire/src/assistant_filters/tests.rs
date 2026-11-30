use crate::proto::wrapper::xlqy3::proto as p;
use crate::{
    encode_assistant_config, AssistantActivityConfigState, AssistantConfigState,
    AssistantTargetFilterState,
};

#[test]
fn full_config_preserves_nullable_switch_and_memo_for_every_activity() {
    for enabled in [None, Some(false), Some(true)] {
        for lines in [
            vec![],
            vec![
                "矿石".into(),
                "".into(),
                "矿石".into(),
                " A,B ".into(),
                "".into(),
            ],
        ] {
            // Arrange
            let expected = AssistantConfigState {
                activities: [0, 4, 2, 3]
                    .map(|kind| AssistantActivityConfigState {
                        kind,
                        enabled: false,
                        filter: AssistantTargetFilterState {
                            name_filter_enabled: enabled,
                            include_exact_names: lines.clone(),
                            ..Default::default()
                        },
                    })
                    .to_vec(),
                ..Default::default()
            };
            // Act: real public C2S encoder, generated table, same decoder as S2C.
            let bytes = encode_assistant_config(
                17,
                0,
                4,
                8,
                xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
                &expected,
            );
            let root = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
            let message = root.msg_as_c2s_assistant_update_config().unwrap();
            let actual = crate::decode::assistant_config(message.config().unwrap());
            // Assert
            assert_eq!(
                message.config_version(),
                xlqy_core::assistant::CONFIG_SCHEMA_VERSION
            );
            assert_eq!(actual, expected);
        }
    }
}
