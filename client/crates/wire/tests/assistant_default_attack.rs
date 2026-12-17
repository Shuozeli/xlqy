//! The server loads the default attack skills into an assistant that has none.
//! A released client learns of it from an ordinary configuration push, also
//! while the player has the assistant window open.

use xlqy_wire::{proto::wrapper::xlqy3::proto as p, *};

/// The push for `keys` in the attack rows, through the real decoder.
fn push(editor: &mut AssistantConfigEditor, revision: u64, keys: &[u8]) {
    let mut builder = flatbuffers::FlatBufferBuilder::new();
    let rows: Vec<_> = keys
        .iter()
        .map(|key| {
            p::AssistantSkillSlot::create(
                &mut builder,
                &p::AssistantSkillSlotArgs {
                    quick_slot: *key,
                    min_interval_ms: 3_000,
                    ..Default::default()
                },
            )
        })
        .collect();
    let rows = builder.create_vector(&rows);
    let config = p::AssistantConfig::create(
        &mut builder,
        &p::AssistantConfigArgs {
            attack_skills: Some(rows),
            ..Default::default()
        },
    );
    let changed = p::S2cAssistantConfigChanged::create(
        &mut builder,
        &p::S2cAssistantConfigChangedArgs {
            config_version: xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
            config_revision: revision,
            validated_config: Some(config),
            ..Default::default()
        },
    );
    let wrapper = p::S2cWrapper::create(
        &mut builder,
        &p::S2cWrapperArgs {
            msg_type: p::AnyS2c::S2cAssistantConfigChanged,
            msg: Some(changed.as_union_value()),
        },
    );
    builder.finish_size_prefixed(wrapper, None);
    let S2cKind::AssistantConfigChanged {
        config_version,
        config_revision,
        validated_config,
    } = decode_s2c(builder.finished_data())
    else {
        panic!("not a configuration push");
    };
    editor.apply_server(config_version, config_revision, validated_config);
}

fn shown_keys(editor: &AssistantConfigEditor) -> Vec<Option<u8>> {
    (0..6)
        .filter_map(|row| editor.skill_slot(false, row))
        .filter(|row| !row.disabled)
        .map(|row| row.quick_slot)
        .collect()
}

#[test]
fn an_open_window_shows_the_loaded_rows_and_can_start_and_save() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    push(&mut editor, 1, &[]);

    // Act
    push(&mut editor, 2, &[0, 1, 2, 3]);

    // Assert
    assert_eq!(shown_keys(&editor), [Some(0), Some(1), Some(2), Some(3)]);
    assert!(editor.saved_bindings_ready());
    assert_eq!(editor.begin_save(7), Ok(()));
}

#[test]
fn unsaved_changes_survive_the_loaded_rows() {
    // Arrange
    let mut editor = AssistantConfigEditor::default();
    push(&mut editor, 1, &[]);
    editor.set_skill_slot(false, 0, xlqy_core::AssistantQuickSlot::from_index(9));

    // Act
    push(&mut editor, 2, &[0, 1, 2, 3]);

    // Assert: the window offers to reload instead of dropping his changes.
    assert_eq!(shown_keys(&editor), [Some(9)]);
    assert!(
        editor.feedback.contains("请重新载入"),
        "{}",
        editor.feedback
    );
    assert!(editor.saved_bindings_ready());
}
