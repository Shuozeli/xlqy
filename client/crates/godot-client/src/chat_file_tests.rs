use xlqy_core::ChatLine;

use super::*;

const NOW: Moment = Moment { unix: 1_000_000, month: 12, day: 27, minute_of_day: 720 };

fn wait_for(path: &Path, there: bool) {
    for _ in 0..200 {
        if path.exists() == there {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    panic!("{} there: {}", path.display(), !there);
}

#[test]
fn talk_is_there_again_after_a_restart_and_gone_after_clearing() {
    // Arrange
    let dir = std::env::temp_dir().join(format!("xlqy-chat-file-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("a folder");
    let mut model = UiModel::default();
    let mut file = ChatFile::open(Some(&dir), &mut model, NOW);
    let line = ChatLine { serial: 1, from: "甲".into(), text: "你好".into(), ..Default::default() };
    model.chat_window.observe(&[line], "我", NOW);

    // Act
    file.save(&mut model, SAVE_EVERY_MS);
    wait_for(&dir.join(HISTORY), true);
    let mut next = UiModel::default();
    let mut next_file = ChatFile::open(Some(&dir), &mut next, NOW);
    let kept: Vec<String> = next.chat_window.history.past("我").map(|past| past.line.text.clone()).collect();
    xlqy_core::reduce(&mut next, xlqy_core::UiEvent::ChatClearConfirmed);
    next_file.save(&mut next, SAVE_EVERY_MS + 1);

    // Assert
    assert_eq!(kept, ["你好"]);
    wait_for(&dir.join(HISTORY), false);
    let _ = std::fs::remove_dir_all(dir);
}
