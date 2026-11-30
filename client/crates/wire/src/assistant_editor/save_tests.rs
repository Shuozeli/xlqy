use super::AssistantConfigEditor;
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::assistant::CONFIG_SCHEMA_VERSION;

#[test]
fn save_frame_carries_the_draft_on_the_editor_base_revision() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    editor.apply_server(CONFIG_SCHEMA_VERSION, 7, Default::default());
    editor.draft.auto_team = true;
    editor.begin_save(41).unwrap();

    // Act
    let frame = editor.encode_save(41, 3, 9);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let message = wrapper.msg_as_c2s_assistant_update_config().unwrap();
    assert_eq!(message.client_request_id(), 41);
    assert_eq!(message.run_id(), 3);
    assert_eq!(message.expected_runtime_revision(), 9);
    assert_eq!(message.expected_config_revision(), 7);
    assert_eq!(message.config_version(), CONFIG_SCHEMA_VERSION);
    assert!(message.config().unwrap().auto_team());
}

#[test]
fn unloaded_editor_saves_with_the_minimum_config_version() {
    // Arrange
    let editor = AssistantConfigEditor::default();

    // Act
    let frame = editor.encode_save(1, 0, 0);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
    let message = wrapper.msg_as_c2s_assistant_update_config().unwrap();
    assert_eq!(message.config_version(), 1);
}
