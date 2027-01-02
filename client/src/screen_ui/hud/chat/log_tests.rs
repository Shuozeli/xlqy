use xlqy_testkit::UiRenderTree;

use super::super::log_chrome::scroll_index_from_thumb_y;
use super::*;
use crate::screen_ui::root::SourcePlane;
use crate::ui::{system_log_option_allows, UiEvent};

struct Screen {
    context: egui::Context,
    world: ui::WorldSnapshot,
    model: ui::UiModel,
}

fn line(channel: u8, from: &str, text: &str) -> ui::ChatLine {
    ui::ChatLine { channel, from: from.into(), text: text.into(), ..Default::default() }
}

impl Screen {
    fn with(lines: Vec<ui::ChatLine>) -> Self {
        // Without the game's fonts Chinese text has no width.
        let context = egui::Context::default();
        context.set_fonts(crate::screen_ui::fonts::definitions());
        let mut world = ui::WorldSnapshot::default();
        world.char.name = "我".into();
        let log = std::sync::Arc::make_mut(&mut world.chat_log);
        for line in lines {
            ui::push_capped_line(log, line);
        }
        Self { context, world, model: ui::UiModel::default() }
    }

    fn frame(&self, events: Vec<egui::Event>) -> (Vec<UiEvent>, UiRenderTree) {
        let (out, trace, _) = self.frame_with_areas(events);
        (out, trace)
    }

    /// Whether the window keeps a click at `at` from the map.
    fn takes(&self, at: egui::Pos2) -> bool {
        self.frame(Vec::new());
        self.frame_with_areas(Vec::new()).2.iter().any(|area| area.contains(at))
    }

    fn frame_with_areas(&self, events: Vec<egui::Event>) -> (Vec<UiEvent>, UiRenderTree, Vec<egui::Rect>) {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(viewport);
        let (mut rects, mut out, mut trace) = Default::default();
        let input = egui::RawInput { screen_rect: Some(viewport), events, ..Default::default() };
        let _ = self.context.run_ui(input, |ui| {
            let mut frame = HudFrame::new(plane, &mut rects, &mut out, &mut trace);
            super::draw(ui, &mut frame, &self.world, &self.model);
            super::super::name_list::draw_mentions(ui, &mut frame, &self.world, &self.model);
        });
        (out, trace, rects)
    }

    fn click(&self, at: egui::Pos2) -> Vec<UiEvent> {
        self.press(at, egui::PointerButton::Primary)
    }

    fn press(&self, at: egui::Pos2, button: egui::PointerButton) -> Vec<UiEvent> {
        self.frame(Vec::new());
        self.frame(vec![egui::Event::PointerMoved(at)]);
        let button = |pressed| egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        self.frame(vec![button(true)]);
        self.frame(vec![button(false)]).0
    }

    /// Middle of the recorded node.
    fn centre(&self, id: &str) -> egui::Pos2 {
        self.frame(Vec::new());
        let (_, trace) = self.frame(Vec::new());
        let rect = trace.nodes.iter().find(|node| node.id == id).and_then(|node| node.rect).expect(id);
        egui::pos2(
            (rect.x as f32 + rect.width as f32 * 0.5) / 100.0,
            (rect.y as f32 + rect.height as f32 * 0.5) / 100.0,
        )
    }
}

fn said(index: usize) -> ui::ChatLine {
    line(ui::chat_channel::WORLD, "甲", &format!("第{index}句"))
}

/// The top of a recorded line in source pixels.
fn top(trace: &UiRenderTree, id: &str) -> f32 {
    trace.nodes.iter().find(|node| node.id == id).and_then(|node| node.rect).expect(id).y as f32 / 100.0
}

fn has(trace: &UiRenderTree, id: &str) -> bool {
    trace.nodes.iter().any(|node| node.id == id)
}

#[test]
fn a_click_on_a_name_opens_the_name_menu() {
    // Arrange
    let screen = Screen::with(vec![line(ui::chat_channel::WORLD, "云游子", "缺一个道家")]);
    let name = screen.centre("hud.chat.log.0.sender");

    // Act
    let events = screen.click(name);

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ChatPlayerMenuOpened { name, .. }] if name == "云游子"));
}

#[test]
fn the_right_button_on_a_name_speaks_to_him() {
    // Arrange
    let screen = Screen::with(vec![line(ui::chat_channel::WORLD, "云游子", "缺一个道家")]);
    let name = screen.centre("hud.chat.log.0.sender");

    // Act
    let events = screen.press(name, egui::PointerButton::Secondary);

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ChatMention(name)] if name == "云游子"));
}

#[test]
fn a_click_on_a_place_walks_there() {
    // Arrange
    let screen = Screen::with(vec![line(ui::chat_channel::WORLD, "云游子", "首领在 [杭州城 (12800, 6400)]")]);
    let place = screen.centre("hud.chat.log.0.place");

    // Act
    let events = screen.click(place);

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ChatPlace(place)] if place.map_name == "杭州城" && place.x == 12_800));
}

#[test]
fn a_click_on_an_offered_name_puts_it_into_the_line() {
    // Arrange
    let mut screen = Screen::with(vec![line(ui::chat_channel::WORLD, "云游子", "早")]);
    screen.model.chat_draft = "你好@".into();
    let offered = screen.centre("hud.chat.mention.0");

    // Act
    let events = screen.click(offered);

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ChatMention(name)] if name == "云游子"));
}

#[test]
fn only_names_and_places_take_a_click_from_the_map() {
    // Arrange
    let screen = Screen::with(vec![line(ui::chat_channel::WORLD, "云游子", "缺一个道家")]);
    let name = screen.centre("hud.chat.log.0.sender");

    // Act
    let taken = [name, egui::pos2(150.0, name.y), egui::pos2(150.0, name.y - 40.0)].map(|at| screen.takes(at));

    // Assert
    assert_eq!(taken, [true, false, false]);
}

#[test]
fn the_newest_of_seven_rows_stands_at_the_bottom() {
    // Arrange
    let screen = Screen::with((0..9).map(said).collect());

    // Act
    let (_, trace) = screen.frame(Vec::new());

    // Assert
    assert_eq!((top(&trace, "hud.chat.log.8"), top(&trace, "hud.chat.log.2")), (436.0, 352.0));
    assert!(!has(&trace, "hud.chat.log.1"));
}

#[test]
fn the_newest_of_six_system_rows_stands_on_the_bottom_bar() {
    // Arrange
    let screen = Screen::with((0..9).map(|index| system(&format!("你得到了{index}经验"))).collect());

    // Act
    let (_, trace) = screen.frame(Vec::new());

    // Assert
    assert_eq!((top(&trace, "hud.system-log.8"), top(&trace, "hud.system-log.3")), (521.0, 451.0));
    assert!(!has(&trace, "hud.system-log.2"));
}

#[test]
fn both_boxes_full_stand_above_each_other_and_only_their_bars_take_clicks() {
    // Arrange
    let mut lines: Vec<ui::ChatLine> = (0..20).map(said).collect();
    lines.extend((0..20).map(|index| system(&format!("你得到了{index}经验"))));
    lines.push(line(ui::chat_channel::GM, "", "停机维护"));
    let mut screen = Screen::with(lines);
    screen.model.system_options[ui::SystemOption::ChatBackground.index()] = true;

    // Act
    let (_, trace, taken) = screen.frame_with_areas(Vec::new());

    // Assert: every chat row ends above the system rows, and those on the bar.
    let ends = |prefix: &str| {
        let rows = trace
            .nodes
            .iter()
            .filter(|node| node.id.starts_with(prefix) && !node.id.ends_with(".edge"));
        let rects: Vec<_> = rows.filter_map(|node| node.rect).collect();
        let top = rects.iter().map(|rect| rect.y).min().expect("rows");
        let bottom = rects.iter().map(|rect| rect.y + rect.height as i32).max().expect("rows");
        (top as f32 / 100.0, bottom as f32 / 100.0)
    };
    assert_eq!(ends("hud.chat.log."), (351.0, 450.0));
    assert_eq!(ends("hud.system-log."), (449.0, 535.0));
    assert_eq!(top(&trace, "hud.gm-log"), 324.0);
    // A click beside the names goes to the map, in all thirteen rows.
    for y in [355.0, 445.0, 458.0, 528.0] {
        assert!(!taken.iter().any(|area| area.contains(egui::pos2(300.0, y))), "{y}");
    }
}

#[test]
fn hiding_the_system_log_reclaims_all_of_its_rows() {
    // Arrange
    let mut screen = Screen::with(vec![said(0), system("你得到了120仙币")]);
    screen.model.system_options[ui::SystemOption::SystemLog.index()] = false;

    // Act
    let (_, trace) = screen.frame(Vec::new());

    // Assert
    assert_eq!((top(&trace, "hud.chat.log.0"), top(&trace, "hud.chat-log.scroll.up")), (520.0, 432.0));
    assert!(!has(&trace, "hud.system-log.0"));
}

#[test]
fn a_higher_system_box_lifts_the_chat_as_much() {
    // Arrange
    let mut screen = Screen::with(vec![said(0), system("你得到了120仙币")]);
    screen.model.chat_window.system_box.set_rows(9);

    // Act
    let (_, trace) = screen.frame(Vec::new());

    // Assert: three rows of fourteen pixels more than with six.
    let ids = ["hud.chat.log.0", "hud.system-log.0", "hud.system-log.scroll.up"];
    assert_eq!(ids.map(|id| top(&trace, id)), [436.0 - 42.0, 521.0, 449.0 - 42.0]);
}

#[test]
fn dragging_the_upper_edge_changes_the_number_of_rows() {
    // Arrange
    let screen = Screen::with(vec![system("你得到了120仙币")]);
    let edge = screen.centre("hud.system-log.edge");
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    screen.frame(vec![egui::Event::PointerMoved(edge)]);
    screen.frame(vec![button(edge, true)]);

    // Act
    let events = screen.frame(vec![egui::Event::PointerMoved(edge - egui::vec2(0.0, 28.0))]).0;

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::SystemBoxRows(8)]));
}

fn gain(text: &str) -> ui::ChatLine {
    ui::ChatLine {
        system_kind: xlqy_core::SystemLineKind::Gain,
        ..system(text)
    }
}

#[test]
fn a_kind_left_out_is_not_in_the_box() {
    // Arrange
    let mut screen = Screen::with(vec![system("传送阵已打开"), gain("你得到了120仙币")]);
    let before = screen.frame(Vec::new()).1;
    xlqy_core::reduce(&mut screen.model, UiEvent::SystemBoxShort);

    // Act
    let after = screen.frame(Vec::new()).1;

    // Assert
    assert!(has(&before, "hud.system-log.1"));
    assert!(has(&after, "hud.system-log.0") && !has(&after, "hud.system-log.1"));
}

#[test]
fn the_menu_of_the_system_box_offers_every_choice() {
    // Arrange
    let mut screen = Screen::with(vec![system("传送阵已打开")]);
    let opened = screen.click(screen.centre("hud.system-log.filter"));
    screen.model.chat_window.system_box.menu_open = true;

    // Act
    let all = screen.click(screen.centre("hud.system-log.menu.preset.all"));
    let short = screen.click(screen.centre("hud.system-log.menu.short"));
    let important = screen.click(screen.centre("hud.system-log.menu.preset.important"));
    let refusals = screen.click(screen.centre("hud.system-log.menu.kind.2"));
    let celebration = screen.click(screen.centre("hud.system-log.menu.kind.5"));
    let clear = screen.click(screen.centre("hud.system-log.menu.clear"));

    // Assert
    assert!(matches!(opened.as_slice(), [UiEvent::SystemBoxMenu]));
    assert!(matches!(
        all.as_slice(),
        [UiEvent::SystemBoxPreset(xlqy_core::chat_window::SystemFilterPreset::All)]
    ));
    assert!(matches!(short.as_slice(), [UiEvent::SystemBoxShort]));
    assert!(matches!(
        important.as_slice(),
        [UiEvent::SystemBoxPreset(xlqy_core::chat_window::SystemFilterPreset::Important)]
    ));
    assert!(matches!(
        refusals.as_slice(),
        [UiEvent::SystemBoxKind(xlqy_core::SystemLineKind::Refusal)]
    ));
    assert!(matches!(
        celebration.as_slice(),
        [UiEvent::SystemBoxKind(xlqy_core::SystemLineKind::Celebration)]
    ));
    assert!(matches!(clear.as_slice(), [UiEvent::SystemBoxClear]));
}

#[test]
fn a_press_beside_the_menu_closes_it() {
    // Arrange
    let mut screen = Screen::with(vec![system("传送阵已打开")]);
    screen.model.chat_window.system_box.menu_open = true;
    screen.frame(Vec::new());
    let beside = egui::pos2(700.0, 200.0);
    screen.frame(vec![egui::Event::PointerMoved(beside)]);
    let press = egui::Event::PointerButton {
        pos: beside,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    };

    // Act
    let events = screen.frame(vec![press]).0;

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::SystemBoxMenu]));
}

#[test]
fn a_long_line_goes_on_in_the_next_row() {
    // Arrange
    let screen = Screen::with(vec![line(ui::chat_channel::WORLD, "甲", &"仙".repeat(50))]);

    // Act
    screen.frame(Vec::new());
    let (_, trace) = screen.frame(Vec::new());

    // Assert
    assert_eq!(top(&trace, "hud.chat.log.0"), 422.0);
}

#[test]
fn system_lines_stand_below_the_chat() {
    // Arrange
    let screen = Screen::with(vec![said(0), system("你得到了120仙币")]);

    // Act
    let (_, trace) = screen.frame(Vec::new());

    // Assert
    assert_eq!((top(&trace, "hud.chat.log.0"), top(&trace, "hud.system-log.0")), (436.0, 521.0));
}

#[test]
fn both_scroll_bars_are_as_high_as_their_rows() {
    // Arrange
    let screen = Screen::with(vec![said(0), system("你得到了120仙币")]);

    // Act
    let (_, trace) = screen.frame(Vec::new());

    // Assert
    let ends = ["hud.chat-log.scroll.up", "hud.chat-log.scroll.down", "hud.system-log.scroll.up", "hud.system-log.scroll.down"];
    assert_eq!(ends.map(|id| top(&trace, id)), [348.0, 437.0, 449.0, 522.0]);
}

#[test]
fn lines_stand_still_when_the_player_reads_further_up() {
    // Arrange
    let mut screen = Screen::with((0..20).map(said).collect());
    screen.frame(Vec::new());
    screen.model.chat_scroll = 5;
    screen.frame(Vec::new());

    // Act
    ui::push_capped_line(std::sync::Arc::make_mut(&mut screen.world.chat_log), said(20));
    let (events, trace) = screen.frame(Vec::new());

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ChatScroll(6)]));
    assert_eq!(top(&trace, "hud.chat.log.14"), 436.0);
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
fn filter_menu_flips_left_when_chat_right_edge_is_near_screen_edge() {
    let mut screen = Screen::with(vec![system("传送阵已打开")]);
    screen.model.chat_window.hud_place = HudChatPlace {
        x: 280.0,
        bottom: 535.0,
        width: 480.0,
        chat_rows: 7,
    };
    screen.model.chat_window.system_box.menu_open = true;

    let (_, trace) = screen.frame(Vec::new());
    let rect_of = |id: &str| {
        let r = trace
            .nodes
            .iter()
            .find(|node| node.id == id)
            .and_then(|node| node.rect)
            .expect(id);
        (
            r.x as f32 / 100.0,
            r.y as f32 / 100.0,
            r.width as f32 / 100.0,
            r.height as f32 / 100.0,
        )
    };
    let button = rect_of("hud.system-log.filter");
    let menu = rect_of("hud.system-log.menu");

    assert!(
        menu.0 + menu.2 <= button.0,
        "menu {menu:?} must flip left of button {button:?} near right screen edge"
    );
    assert!(menu.0 >= 0.0 && menu.0 + menu.2 <= 800.0, "menu {menu:?} must stay on screen");
}

#[test]
fn dragging_the_handles_moves_and_resizes_hud_chat_while_plain_text_stays_click_through() {
    let mut screen = Screen::with(vec![line(ui::chat_channel::WORLD, "云游子", "缺一个道家")]);
    screen.model.chat_window.hud_place = HudChatPlace {
        x: 40.0,
        bottom: 520.0,
        width: 360.0,
        chat_rows: 7,
    };
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };

    // 1. Plain non-link chat text does NOT register in interactive_rects,
    //    while all five handles DO.
    let name = screen.centre("hud.chat.log.0.sender");
    let plain_text_pt = egui::pos2(220.0, name.y);
    assert!(!screen.takes(plain_text_pt), "plain non-link chat text must pass clicks through to map");
    for handle_id in [
        "hud.chat-log.handle.move",
        "hud.chat-log.handle.top",
        "hud.chat-log.handle.left",
        "hud.chat-log.handle.right",
        "hud.chat-log.handle.corner",
    ] {
        let pt = screen.centre(handle_id);
        assert!(screen.takes(pt), "{handle_id} must be interactive");
    }

    // 2. Dragging move handle moves the window.
    let move_pt = screen.centre("hud.chat-log.handle.move");
    screen.frame(vec![egui::Event::PointerMoved(move_pt)]);
    screen.frame(vec![button(move_pt, true)]);
    let moved = screen
        .frame(vec![egui::Event::PointerMoved(move_pt + egui::vec2(30.0, -20.0))])
        .0;
    screen.frame(vec![button(move_pt + egui::vec2(30.0, -20.0), false)]);
    assert!(
        matches!(moved.as_slice(), [UiEvent::HudChatPlace(p)] if (p.x - 70.0).abs() < 0.5 && (p.bottom - 500.0).abs() < 0.5),
        "expected move event, got {} events",
        moved.len()
    );

    // 3. Dragging right handle widens the window while keeping x anchored.
    let right_pt = screen.centre("hud.chat-log.handle.right");
    screen.frame(vec![egui::Event::PointerMoved(right_pt)]);
    screen.frame(vec![button(right_pt, true)]);
    let widened = screen
        .frame(vec![egui::Event::PointerMoved(right_pt + egui::vec2(45.0, 0.0))])
        .0;
    screen.frame(vec![button(right_pt + egui::vec2(45.0, 0.0), false)]);
    assert!(
        matches!(widened.as_slice(), [UiEvent::HudChatPlace(p)] if (p.x - 40.0).abs() < 0.5 && (p.width - 405.0).abs() < 0.5),
        "expected widen event, got {} events",
        widened.len()
    );

    // 4. Dragging top resize handle increases chat_rows while keeping bottom anchored.
    let top_pt = screen.centre("hud.chat-log.handle.top");
    screen.frame(vec![egui::Event::PointerMoved(top_pt)]);
    screen.frame(vec![button(top_pt, true)]);
    let taller = screen
        .frame(vec![egui::Event::PointerMoved(top_pt - egui::vec2(0.0, 28.0))])
        .0;
    screen.frame(vec![button(top_pt - egui::vec2(0.0, 28.0), false)]);
    assert!(
        matches!(taller.as_slice(), [UiEvent::HudChatPlace(p)] if p.chat_rows == 9 && (p.bottom - 520.0).abs() < 0.5),
        "expected taller rows event, got {} events",
        taller.len()
    );

    // 5. Dragging top-right corner resizes width and chat_rows simultaneously.
    let corner_pt = screen.centre("hud.chat-log.handle.corner");
    screen.frame(vec![egui::Event::PointerMoved(corner_pt)]);
    screen.frame(vec![button(corner_pt, true)]);
    let cornered = screen
        .frame(vec![egui::Event::PointerMoved(corner_pt + egui::vec2(35.0, -28.0))])
        .0;
    screen.frame(vec![button(corner_pt + egui::vec2(35.0, -28.0), false)]);
    assert!(
        matches!(cornered.as_slice(), [UiEvent::HudChatPlace(p)] if (p.width - 395.0).abs() < 0.5 && p.chat_rows == 9),
        "expected corner resize event, got {} events",
        cornered.len()
    );
}

#[test]
fn double_clicking_move_handle_resets_hud_chat_place_to_default() {
    let mut screen = Screen::with(vec![said(0)]);
    screen.model.chat_window.hud_place = HudChatPlace {
        x: 120.0,
        bottom: 480.0,
        width: 300.0,
        chat_rows: 10,
    };
    let move_pt = screen.centre("hud.chat-log.handle.move");
    let button = |pressed| egui::Event::PointerButton {
        pos: move_pt,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    screen.frame(vec![egui::Event::PointerMoved(move_pt)]);
    let mut events = Vec::new();
    for _ in 0..2 {
        events.extend(screen.frame(vec![button(true)]).0);
        events.extend(screen.frame(vec![button(false)]).0);
    }
    assert!(
        events
            .iter()
            .any(|event| matches!(event, UiEvent::HudChatPlace(p) if *p == HudChatPlace::default())),
        "double-clicking move handle must reset to default (got {} events)",
        events.len()
    );
}

#[test]
fn resizing_from_the_screen_edge_does_not_scroll_or_move_the_right_side() {
    let mut screen = Screen::with((0..30).map(said).collect());
    let up = screen.centre("hud.chat-log.scroll.up");
    assert!(matches!(screen.click(up).as_slice(), [UiEvent::ChatScroll(7)]));
    assert!(screen.takes(up + egui::vec2(0.0, 18.0)), "paging must not move the character");
    let start = screen.centre("hud.chat-log.handle.left");
    let button = |pos, pressed| egui::Event::PointerButton {
        pos, pressed, button: egui::PointerButton::Primary, modifiers: egui::Modifiers::NONE,
    };
    screen.frame(vec![egui::Event::PointerMoved(start)]);
    screen.frame(vec![button(start, true)]);
    for (dx, x) in [(30.0, 30.0), (270.0, 240.0), (60.0, 60.0)] {
        let at = start + egui::vec2(dx, 0.0);
        let events = screen.frame(vec![egui::Event::PointerMoved(at)]).0;
        assert!(matches!(events.as_slice(), [UiEvent::HudChatPlace(p)] if p.x == x && p.right_edge() == 491.0));
        for e in events {
            xlqy_core::reduce(&mut screen.model, e);
        }
    }
    screen.frame(vec![button(start + egui::vec2(60.0, 0.0), false)]);
    assert_eq!(screen.model.chat_scroll, 0);
}

#[test]
fn compact_and_fold_keep_notices_and_restore_without_a_dead_click_area() {
    let mut screen = Screen::with(vec![said(0), line(ui::chat_channel::GM, "", "公告")]);
    screen.model.chat_notice = Some("提示".into());
    let click = |screen: &mut Screen, id| {
        let events = screen.click(screen.centre(id));
        assert_eq!(events.len(), 1);
        for e in events {
            xlqy_core::reduce(&mut screen.model, e);
        }
    };
    click(&mut screen, "hud.chat-log.compact");
    assert_eq!(screen.model.chat_window.active_hud_place(), HudChatPlace::compact());
    let old = screen.centre("hud.chat-log.handle.right");
    click(&mut screen, "hud.chat-log.fold");
    let (_, trace) = screen.frame(Vec::new());
    for id in ["hud.chat-log.expand", "hud.gm-log", "hud.system-log.local-notice"] {
        assert!(has(&trace, id), "{id}");
    }
    assert!(!has(&trace, "hud.chat-log.scroll.up"));
    assert!(!screen.takes(old));
    click(&mut screen, "hud.chat-log.expand");
    assert!(screen.takes(old));
    click(&mut screen, "hud.chat-log.compact");
    assert_eq!(screen.model.chat_window.active_hud_place(), HudChatPlace::default());
}

#[test]
fn scaled_filter_button_and_menu_stay_inside_the_hud() {
    use xlqy_core::chat_window::hud_place::FREE;
    for scale in [0.7, 0.8, 0.9, 1.0, 1.1, 1.2] {
        for x in [0.0, 145.0, 800.0] {
            let p = HudChatPlace::default().moved((x, -600.0), 6, scale);
            let (button, menu) = system_box::filter_layout(p, p.system_top(6), 250.0, scale);
            for (left, top, width, height) in [button, menu] {
                assert!(left >= FREE.0 && (left + width) * scale <= FREE.2 + 0.001);
                assert!(FREE.3 - (FREE.3 - top) * scale >= FREE.1 - 0.001);
                assert!(top + height <= FREE.3);
            }
            assert!(menu.0 + menu.2 <= button.0 || menu.0 >= button.0 + button.2);
        }
    }
}
