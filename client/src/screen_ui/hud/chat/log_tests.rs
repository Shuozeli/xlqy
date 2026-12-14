use super::super::log_chrome::scroll_index_from_thumb_y;
use super::*;
use crate::ui::system_log_option_allows;

#[test]
fn source_text_width_matches_six_pixel_ansi_bytes() {
    // Arrange
    let text = "【公】甲：abc";

    // Act
    let width = source_text_width(text);

    // Assert: five full-width glyphs at 12px plus three ASCII at 6px.
    assert_eq!(width, 78.0);
}

fn system(text: &str) -> ui::ChatLine {
    ui::ChatLine {
        channel: ui::chat_channel::SYSTEM,
        text: text.into(),
        ..Default::default()
    }
}

fn item_receipt(text: &str) -> ui::ChatLine {
    ui::ChatLine {
        item_receipt: true,
        ..system(text)
    }
}

#[test]
fn system_log_options_filter_friend_and_item_tips() {
    // Arrange
    let mut options = ui::UiModel::default().system_options;
    assert!(system_log_option_allows(&options, &system("好友『小明』上线了")));
    assert!(system_log_option_allows(&options, &item_receipt("你得到了金创药，数量：1")));
    options[ui::SystemOption::FriendPresenceTip.index()] = false;
    options[ui::SystemOption::ItemAcquisitionTip.index()] = false;
    options[ui::SystemOption::GoldAcquisitionTip.index()] = false;

    // Act
    let friend = system_log_option_allows(&options, &system("好友『小明』上线了"));
    let item = system_log_option_allows(&options, &item_receipt("你得到了金创药，数量：1"));

    // Assert
    assert!(!friend);
    assert!(!item);
}

#[test]
fn item_tip_option_reads_the_tag_not_the_text() {
    // Arrange: an untagged line with the receipt wording stays visible.
    let mut options = ui::UiModel::default().system_options;
    options[ui::SystemOption::ItemAcquisitionTip.index()] = false;

    // Act
    let untagged = system_log_option_allows(&options, &system("你得到了金创药，数量：1"));
    let english = system_log_option_allows(&options, &item_receipt("You got Healing Salve, quantity: 1"));

    // Assert
    assert!(untagged);
    assert!(!english);
}

#[test]
fn tip_options_do_not_hide_unrelated_lines_that_share_a_word() {
    // Arrange
    let mut options = ui::UiModel::default().system_options;
    options[ui::SystemOption::FriendPresenceTip.index()] = false;
    options[ui::SystemOption::ItemAcquisitionTip.index()] = false;
    options[ui::SystemOption::GoldAcquisitionTip.index()] = false;

    // Act
    let shown = [
        "已开启离线挂机：下线后按最近7天在线挂机效率的70%结算",
        "小明不在线，暂不能撤销（上线后再试）",
        "你得到了1200经验",
        "金钱不足",
    ]
    .map(|text| system_log_option_allows(&options, &system(text)));

    // Assert
    assert_eq!(shown, [true; 4]);
}

#[test]
fn stat_gain_and_loss_lines_ignore_item_and_gold_tip_options() {
    // Arrange
    let mut options = ui::UiModel::default().system_options;
    options[ui::SystemOption::ItemAcquisitionTip.index()] = false;
    options[ui::SystemOption::GoldAcquisitionTip.index()] = false;

    // Act
    let shown = [
        "你得到了120仙币",
        "你失去了50仙币",
        "你得到了1200经验",
        "你存了100仙币",
    ]
    .map(|text| system_log_option_allows(&options, &system(text)));

    // Assert
    assert_eq!(shown, [true; 4]);
}

#[test]
fn scroll_thumb_drag_maps_pointer_y_to_line_index() {
    assert_eq!(scroll_index_from_thumb_y(479.0, 390.0, 479.0, 20), 0);
    assert_eq!(scroll_index_from_thumb_y(390.0, 390.0, 479.0, 20), 20);
    assert_eq!(scroll_index_from_thumb_y(434.5, 390.0, 479.0, 20), 12);
}

#[test]
fn chat_line_wraps_by_source_pixel_width() {
    let wrapped = wrap_chat_line("abcdefghij", 30.0);
    assert_eq!(wrapped, vec!["abcde", "fghij"]);
    let cjk = wrap_chat_line("一二三四", 24.0);
    assert_eq!(cjk, vec!["一二", "三四"]);
}
