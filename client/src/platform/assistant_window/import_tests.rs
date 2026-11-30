use super::import::apply_import;
use crate::assistant::{config_file::decode, AssistantServerStatus};
use xlqy_core::assistant::statistics::Snapshot;
use xlqy_wire::proto::wrapper::xlqy3::proto::AnyC2s;

fn ready() -> AssistantServerStatus {
    let mut status = AssistantServerStatus::default();
    status.apply_runtime(7, 10, 1, 1, true, 0, "target".into(), "skill".into());
    assert!(status.apply_statistics(
        7,
        Snapshot {
            sequence: 5,
            ..Default::default()
        }
    ));
    status.config_editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        9,
        decode("").unwrap().config,
    );
    status
}

const FILE: &str = "[基本设置]\n自动组队=0\n生命显示=0\n[助手统计]\n杀怪数量=7\n";

#[test]
fn source_load_saves_the_file_config_and_statistics_together_without_apply() {
    // Arrange
    let mut status = ready();
    let imported = decode(FILE).unwrap();
    let expected = imported.config.clone();
    let mut frames = Vec::new();

    // Act
    let result = apply_import(&mut status, imported, 21, 22, |bytes| {
        frames.push(bytes.to_vec());
        Ok(())
    });

    // Assert
    assert_eq!(result, Ok(false));
    let kinds = frames
        .iter()
        .map(|frame| xlqy_wire::c2s_message_kind(frame).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        kinds,
        [
            AnyC2s::C2sAssistantUpdateConfig.0,
            AnyC2s::C2sAssistantStatisticsImport.0
        ]
    );
    let editor = &status.config_editor;
    assert_eq!(editor.draft, expected);
    assert!(editor.saving);
    assert_eq!(editor.pending_request_id, Some(21));
    assert_eq!(editor.base_revision, 9);
    assert_eq!(status.statistics_pending, Some(22));
}

#[test]
fn source_load_takes_effect_when_the_server_acknowledges_the_imported_config() {
    // Arrange
    let mut status = ready();
    let imported = decode(FILE).unwrap();
    let expected = imported.config.clone();
    apply_import(&mut status, imported, 21, 22, |_| Ok(())).unwrap();

    // Act
    status.config_editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        10,
        expected.clone(),
    );

    // Assert
    let editor = &status.config_editor;
    assert_eq!(editor.saved, expected);
    assert!(!editor.saving);
    assert!(!editor.dirty);
    assert!(!editor.conflict);
    assert!(!editor.saved.auto_team);
    assert!(!editor.saved.show_life);
}

#[test]
fn source_load_sends_nothing_when_statistics_cannot_be_imported() {
    // Arrange
    let mut status = ready();
    status.statistics_pending = Some(3);
    let before = status.config_editor.clone();
    let mut sent = 0;

    // Act
    let result = apply_import(&mut status, decode(FILE).unwrap(), 21, 22, |_| {
        sent += 1;
        Ok(())
    });

    // Assert
    assert!(result.is_err());
    assert_eq!(sent, 0);
    assert_eq!(status.config_editor, before);
}

#[test]
fn source_load_sends_nothing_while_a_save_is_pending() {
    // Arrange
    let mut status = ready();
    status.config_editor.begin_save(20).unwrap();
    let before = status.config_editor.clone();
    let mut sent = 0;

    // Act
    let result = apply_import(&mut status, decode(FILE).unwrap(), 21, 22, |_| {
        sent += 1;
        Ok(())
    });

    // Assert
    assert_eq!(result, Err("正在等待服务端确认".to_string()));
    assert_eq!(sent, 0);
    assert_eq!(status.config_editor, before);
    assert_eq!(status.statistics_pending, None);
}

#[test]
fn source_load_reports_a_lost_connection_without_a_hanging_save() {
    // Arrange
    let mut status = ready();

    // Act
    let result = apply_import(&mut status, decode(FILE).unwrap(), 21, 22, |_| {
        Err("closed")
    });

    // Assert
    assert_eq!(result, Err("连接已断开".to_string()));
    assert!(!status.config_editor.saving);
    assert_eq!(status.config_editor.pending_request_id, None);
    assert_eq!(status.statistics_pending, None);
}
