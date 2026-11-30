use super::*;

#[test]
fn closed_learning_discipline_encodes_without_a_client_script_path() {
    for discipline in LearningDiscipline::ALL {
        // Arrange / Act
        let bytes = encode(discipline);
        let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&bytes).unwrap();
        let command = wrapper.msg_as_c2s_skill_command().unwrap();

        // Assert
        assert_eq!(wrapper.msg_type(), p::AnyC2s::C2sSkillCommand);
        assert_eq!(command.kind(), p::SkillCommandKind::AssistantLearning);
        assert_eq!(command.slot(), discipline.wire());
        assert_eq!(command.skill_id(), Some(""));
    }
}
