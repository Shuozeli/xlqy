use bevy_egui::egui;
use xlqy_core::chat_window::{ChatTab, Moment, PopupPlace};
use xlqy_core::{push_capped_line, ChatFocus, ChatLine, UiEvent, UiModel, WindowId, WorldSnapshot};
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::root::SourcePlane;

struct Screen {
    context: egui::Context,
    world: WorldSnapshot,
    model: UiModel,
}

fn line(channel: u8, from: &str, text: &str) -> ChatLine {
    ChatLine {
        channel,
        from: from.into(),
        text: text.into(),
        ..Default::default()
    }
}

const WORLD: u8 = xlqy_core::chat_channel::WORLD;

impl Screen {
    fn with(lines: Vec<ChatLine>) -> Self {
        // Without the game's fonts Chinese text has no width.
        let context = egui::Context::default();
        context.set_fonts(crate::screen_ui::fonts::definitions());
        let mut screen = Self {
            context,
            world: WorldSnapshot::default(),
            model: UiModel::default(),
        };
        screen.world.char.name = "我".into();
        xlqy_core::reduce(&mut screen.model, UiEvent::ToggleWindow(WindowId::Chat));
        for line in lines {
            screen.say(line);
        }
        screen
    }

    fn say(&mut self, line: ChatLine) {
        push_capped_line(std::sync::Arc::make_mut(&mut self.world.chat_log), line);
        let now = Moment {
            unix: 1_800_000_000,
            month: 1,
            day: 15,
            minute_of_day: 605,
        };
        self.model.chat_window.observe(&self.world.chat_log, "我", now);
    }

    fn frame(&self, events: Vec<egui::Event>) -> (Vec<UiEvent>, UiRenderTree) {
        let viewport = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
        let plane = SourcePlane::from_viewport(viewport).with_ui_scale(self.model.settings.ui_scale.factor());
        let (mut rects, mut out, mut trace) = Default::default();
        let input = egui::RawInput {
            screen_rect: Some(viewport),
            events,
            ..Default::default()
        };
        let _ = self.context.run_ui(input, |_| {
            super::draw(&self.context, plane, &self.world, &self.model, &mut rects, &mut out, &mut trace);
        });
        (out, trace)
    }

    /// The frame once everything has its place.
    fn trace(&self) -> UiRenderTree {
        self.frame(Vec::new());
        self.frame(Vec::new()).1
    }

    fn centre(&self, id: &str) -> egui::Pos2 {
        let trace = self.trace();
        let rect = trace.nodes.iter().find(|node| node.id == id).and_then(|node| node.rect).expect(id);
        egui::pos2(
            (rect.x as f32 + rect.width as f32 * 0.5) / 100.0,
            (rect.y as f32 + rect.height as f32 * 0.5) / 100.0,
        )
    }

    fn click(&self, id: &str) -> Vec<UiEvent> {
        let at = self.centre(id);
        self.frame(vec![egui::Event::PointerMoved(at)]);
        let mut events = self.frame(vec![button(at, true)]).0;
        events.extend(self.frame(vec![button(at, false)]).0);
        events
    }

    fn turn_wheel(&self, id: &str, notches: f32) {
        let at = self.centre(id);
        self.frame(vec![egui::Event::PointerMoved(at)]);
        self.frame(vec![egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, notches),
            phase: egui::TouchPhase::Move,
            modifiers: Default::default(),
        }]);
    }
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

fn text(trace: &UiRenderTree, id: &str) -> String {
    let node = trace.nodes.iter().find(|node| node.id == id).expect(id);
    node.paint
        .iter()
        .find_map(|paint| match paint {
            xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

fn has(trace: &UiRenderTree, id: &str) -> bool {
    trace.nodes.iter().any(|node| node.id == id)
}

fn many() -> Vec<ChatLine> {
    (0..60).map(|index| line(WORLD, "甲", &format!("第{index}句"))).collect()
}

#[test]
fn a_line_has_its_time_its_channel_and_its_day() {
    // Arrange
    let screen = Screen::with(vec![line(WORLD, "甲", "收宝石")]);

    // Act
    let trace = screen.trace();

    // Assert
    assert_eq!(text(&trace, "chat.popup.line.0"), "10:05 [世界] 甲：收宝石");
    assert_eq!(text(&trace, "chat.popup.day.1"), "今天");
}

#[test]
fn a_click_on_a_tab_opens_it() {
    // Arrange
    let screen = Screen::with(vec![line(WORLD, "甲", "收宝石")]);

    // Act
    let events = screen.click("chat.popup.tab.4");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ChatTab(ChatTab::Team)]));
}

#[test]
fn the_loot_tab_offers_to_list_it_under_all_too() {
    // Arrange
    let mut screen = Screen::with(vec![line(WORLD, "小明", "你好")]);
    xlqy_core::reduce(&mut screen.model, UiEvent::ChatTab(ChatTab::Loot));

    // Act
    let events = screen.click("chat.popup.loot-in-overview");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ChatLootInOverview]));
}

#[test]
fn a_private_talk_has_its_own_tab_with_what_is_unread() {
    // Arrange
    let mut told = line(xlqy_core::chat_channel::PRIVATE, "云游子", "在吗");
    told.to = "我".into();
    let screen = Screen::with(vec![told]);

    // Act
    let trace = screen.trace();
    let events = screen.click("chat.popup.talk.0");

    // Assert
    assert_eq!(text(&trace, "chat.popup.talk.0"), "云游子");
    let row = trace.nodes.iter().find(|node| node.id == "chat.popup.talk.0").unwrap();
    assert_eq!(row.paint.len(), 2, "the number of unread lines");
    assert!(matches!(
        events.as_slice(),
        [UiEvent::ChatFocus(ChatFocus::Popup), UiEvent::ChatPartner(Some(name))] if name == "云游子"
    ));
}

#[test]
fn a_click_on_a_name_opens_the_name_menu() {
    // Arrange
    let screen = Screen::with(vec![line(WORLD, "云游子", "缺一个道家")]);

    // Act
    let events = screen.click("chat.popup.line.0.sender");

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ChatPlayerMenuOpened { name, .. }] if name == "云游子"));
}

#[test]
fn new_lines_leave_what_is_being_read_in_place_and_are_offered() {
    // Arrange
    let mut screen = Screen::with(many());
    screen.turn_wheel("chat.popup.line.5", 1.0);
    let read = text(&screen.trace(), "chat.popup.line.6");
    let before = screen.centre("chat.popup.line.6");

    // Act
    screen.say(line(WORLD, "乙", "新的一句"));
    let trace = screen.trace();

    // Assert
    assert_eq!(text(&trace, "chat.popup.line.7"), read);
    assert_eq!(screen.centre("chat.popup.line.7"), before);
    assert_eq!(text(&trace, "chat.popup.newest"), "有新消息");
}

#[test]
fn the_offer_goes_back_to_the_newest_line() {
    // Arrange
    let screen = Screen::with(many());
    screen.turn_wheel("chat.popup.line.5", 1.0);
    assert!(!has(&screen.trace(), "chat.popup.line.0"));

    // Act
    screen.click("chat.popup.newest");

    // Assert
    let trace = screen.trace();
    assert!(has(&trace, "chat.popup.line.0"));
    assert!(!has(&trace, "chat.popup.newest"));
}

#[test]
fn dragging_the_title_moves_the_popup_with_the_pointer_at_every_scale() {
    for scale in xlqy_core::system_settings::UiScale::ALL {
        // Arrange
        let mut screen = Screen::with(Vec::new());
        screen.model.settings.restore_ui_scale(Some(scale));
        screen.model.chat_window.popup = PopupPlace {
            x: 40.0,
            y: 40.0,
            width: 400.0,
            height: 300.0,
        };
        let from = screen.centre("chat.popup.title") - egui::vec2(60.0, 0.0);
        screen.frame(vec![egui::Event::PointerMoved(from)]);
        screen.frame(vec![button(from, true)]);

        // Act
        let events = screen.frame(vec![egui::Event::PointerMoved(from + egui::vec2(20.0, 10.0))]).0;

        // Assert
        let [UiEvent::ChatPopupPlace(place)] = events.as_slice() else {
            panic!("{scale:?}: {} events", events.len());
        };
        assert!(
            (place.x - 60.0).abs() < 0.01 && (place.y - 50.0).abs() < 0.01,
            "{scale:?}: {place:?}"
        );
    }
}

#[test]
fn an_open_popup_takes_no_keys_until_its_line_is_clicked() {
    // Arrange
    let mut screen = Screen::with(Vec::new());
    screen.trace();
    let idle = screen.context.memory(|memory| memory.focused());

    // Act
    let events = screen.click("chat.popup.input");
    for event in events {
        xlqy_core::reduce(&mut screen.model, event);
    }
    screen.trace();

    // Assert
    assert_eq!(idle, None);
    assert_eq!(screen.model.chat_focus, ChatFocus::Popup);
    assert_eq!(
        screen.context.memory(|memory| memory.focused()),
        Some(egui::Id::new("chat.popup.input"))
    );
}

#[test]
fn a_press_beside_the_popup_ends_the_writing() {
    // Arrange
    let mut screen = Screen::with(Vec::new());
    xlqy_core::reduce(&mut screen.model, UiEvent::ChatFocus(ChatFocus::Popup));
    screen.trace();
    let outside = egui::pos2(790.0, 300.0);
    screen.frame(vec![egui::Event::PointerMoved(outside)]);

    // Act
    let events = screen.frame(vec![button(outside, true)]).0;

    // Assert
    assert!(matches!(events.as_slice(), [UiEvent::ChatFocus(ChatFocus::None)]));
}

#[test]
fn the_people_around_can_be_spoken_to() {
    // Arrange
    let mut screen = Screen::with(Vec::new());
    screen.world.nearby = vec![xlqy_core::NearbyPlayer {
        id: "p1".into(),
        name: "云游子".into(),
        level: 31,
        prof: "道家".into(),
    }];
    xlqy_core::reduce(&mut screen.model, UiEvent::ChatPeople);

    // Act
    let events = screen.click("chat.popup.person.0.whisper");

    // Assert
    assert!(matches!(
        events.as_slice(),
        [UiEvent::ChatFocus(ChatFocus::Popup), UiEvent::ChatPartner(Some(name))] if name == "云游子"
    ));
}
