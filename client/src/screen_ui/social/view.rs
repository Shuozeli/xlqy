use super::friend_row;
use super::see_items::see_items;
use crate::screen_ui::{
    assets::ScreenAssets,
    frame::ScreenFrame,
    source_list_box::{self, SourceListBox},
    source_text,
};
use crate::ui::{
    FriendTab, SocialAct, TeamAct, TeamExpMode, TeamInspectionKind, TeamItemMode, UiEvent,
    ViewState, WindowId,
};
use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

const WINDOW: (f32, f32, f32, f32) = (490.0, 18.0, 309.0, 376.0);
const TEAM_WINDOW: (f32, f32, f32, f32) = (490.0, 18.0, 309.0, 376.0);
const FRIEND_WINDOW: (f32, f32, f32, f32) = (690.0, 190.0, 110.0, 320.0);
const USER_DATA_WINDOW: (f32, f32, f32, f32) = (177.0, 218.0, 446.0, 163.0);
const INSPECTION_WINDOW: (f32, f32, f32, f32) = (0.0, 18.0, 320.0, 400.0);
const INSPECTION_PANEL: (f32, f32, f32, f32) = (0.0, 18.0, 309.0, 376.0);
pub(super) const TEXT: egui::Color32 = egui::Color32::from_rgb(229, 221, 188);
const EDGE: egui::Color32 = egui::Color32::from_rgb(70, 130, 128);

pub fn draw(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    window: WindowId,
    state: &ViewState,
    world: &crate::ui::WorldSnapshot,
) {
    let inspection_kind = state
        .user_data
        .as_ref()
        .map(|data| data.inspection_kind.clone())
        .unwrap_or_default();
    if window == WindowId::Friend {
        friend_panel(ui, frame, assets);
    } else if window == WindowId::UserData && inspection_kind != TeamInspectionKind::Unspecified {
        inspection_panel(ui, frame, assets, &inspection_kind);
    } else if window == WindowId::UserData {
        user_data_panel(ui, frame, assets);
    } else {
        panel(ui, frame, assets, window);
    }
    match window {
        WindowId::Nearby => nearby(ui, frame, assets, state),
        WindowId::Team => team(ui, frame, assets, state),
        WindowId::Friend => friend(ui, frame, assets, state),
        WindowId::UserData => userdata(ui, frame, state, world),
        _ => {}
    }
}
fn friend_panel(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, assets: &ScreenAssets) {
    let rect = frame.rect(
        FRIEND_WINDOW.0,
        FRIEND_WINDOW.1,
        FRIEND_WINDOW.2,
        FRIEND_WINDOW.3,
    );
    ui.painter().rect_filled(
        rect,
        0.0,
        egui::Color32::from_rgba_unmultiplied(5, 20, 23, 245),
    );
    if let Some(uri) = assets.image("friend-panel") {
        let panel_rect = frame.rect(690.0, 190.0, 119.0, 19.0);
        egui::Image::from_uri(crate::static_asset_url(uri))
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(panel_rect.size())
            .paint_at(ui, panel_rect);
    }
    frame.record(
        "window.Friend",
        "ui.screen-tree",
        UiNodeKind::Window,
        FRIEND_WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.interactive_rects.push(rect);

    let close_rect = frame.rect(782.0, 196.0, 15.0, 15.0);
    let response = frame.interact(ui, "window.Friend.close", close_rect);
    if let Some(uri) = assets.image("close-button") {
        let frame_index = usize::from(response.is_pointer_button_down_on());
        let uri = if frame_index == 0 {
            uri.to_owned()
        } else {
            crate::static_asset_url("assets/ui/character-team/images/close-button_f001.png")
        };
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(close_rect.size())
            .paint_at(ui, close_rect);
    }
    if response.clicked() {
        frame.events.push(UiEvent::CloseWindow(WindowId::Friend));
    }
    frame.record(
        "window.Friend.close",
        "window.Friend",
        UiNodeKind::Button,
        (782.0, 196.0, 15.0, 15.0),
        Vec::new(),
        Some("typed_ui_event"),
    );
}
fn panel(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, assets: &ScreenAssets, window: WindowId) {
    let geometry = match window {
        WindowId::Team => TEAM_WINDOW,
        WindowId::Friend => FRIEND_WINDOW,
        _ => WINDOW,
    };
    let rect = frame.rect(geometry.0, geometry.1, geometry.2, geometry.3);
    if matches!(window, WindowId::Team | WindowId::Nearby) {
        let image_id = if window == WindowId::Team {
            "team-panel"
        } else {
            "nearby-panel"
        };
        if let Some(uri) = assets.image(image_id) {
            egui::Image::from_uri(uri)
                .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
                .fit_to_exact_size(rect.size())
                .paint_at(ui, rect);
        }
    } else {
        ui.painter().rect_filled(
            rect,
            3.0,
            egui::Color32::from_rgba_unmultiplied(5, 20, 23, 245),
        );
        ui.painter()
            .rect_stroke(rect, 3.0, (2.0, EDGE), egui::StrokeKind::Inside);
    }
    let id = format!("window.{window:?}");
    frame.record(
        &id,
        "ui.screen-tree",
        UiNodeKind::Window,
        geometry,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.interactive_rects.push(rect);
    if !matches!(window, WindowId::Team | WindowId::Nearby) {
        text(
            ui,
            frame,
            &format!("{id}.title"),
            &id,
            (629.0, 48.0, 48.0, 12.0),
            xlqy_core::i18n::tr_ui(window.title()), // a key: translated at display
            TEXT,
        );
    }
    source_window_close(ui, frame, assets, window, (779.0, 28.0));
}

fn source_window_close(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    window: WindowId,
    position: (f32, f32),
) {
    let source = (position.0, position.1, 15.0, 15.0);
    let rect = frame.rect(source.0, source.1, source.2, source.3);
    let response = frame.interact(ui, &format!("window.{window:?}.close"), rect);
    if let Some(uri) = assets.image_frame(
        "close-button",
        usize::from(response.is_pointer_button_down_on()),
    ) {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    }
    if response.clicked() {
        frame.events.push(UiEvent::CloseWindow(window));
    }
    frame.record(
        format!("window.{window:?}.close"),
        format!("window.{window:?}"),
        UiNodeKind::Button,
        source,
        Vec::new(),
        Some("typed_ui_event"),
    );
}

fn inspection_panel(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    kind: &TeamInspectionKind,
) {
    let (window_geometry, panel_geometry, image_id) = if *kind == TeamInspectionKind::Equipment {
        (INSPECTION_PANEL, INSPECTION_PANEL, "panel-inventory")
    } else {
        // SeeState.cpp keeps a 320x400 input window, but KmUiNode::Draw paints
        // 人物状态.img at its native 309x376 size. Stretching the backing image
        // made its baked labels and row rules drift away from the unscaled
        // KmUiLabel coordinates, increasingly toward the lower-right corner.
        (INSPECTION_WINDOW, INSPECTION_PANEL, "character-panel")
    };
    let window_rect = frame.rect(
        window_geometry.0,
        window_geometry.1,
        window_geometry.2,
        window_geometry.3,
    );
    let panel_rect = frame.rect(
        panel_geometry.0,
        panel_geometry.1,
        panel_geometry.2,
        panel_geometry.3,
    );
    if let Some(uri) = assets.image(image_id) {
        // ScreenAssets already resolves declaration paths against the static
        // file origin.  `asset_url` is only for registry ids served by the
        // gameplay server; wrapping this URI produced `/asset/http://...` and
        // left the original SeeState/SeeItem backing image transparent.
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(panel_rect.size())
            .paint_at(ui, panel_rect);
    } else {
        ui.painter().rect_filled(
            panel_rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(5, 20, 23, 245),
        );
    }
    frame.record(
        "window.UserData",
        "ui.screen-tree",
        UiNodeKind::Window,
        window_geometry,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.record(
        "team.inspect.panel",
        "window.UserData",
        UiNodeKind::Image,
        panel_geometry,
        Vec::new(),
        None,
    );
    frame.interactive_rects.push(window_rect);
    source_close(ui, frame, assets, (289.0, 28.0));
}

fn user_data_panel(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, assets: &ScreenAssets) {
    let rect = frame.rect(
        USER_DATA_WINDOW.0,
        USER_DATA_WINDOW.1,
        USER_DATA_WINDOW.2,
        USER_DATA_WINDOW.3,
    );
    if let Some(uri) = assets.image("user-data-panel") {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    } else {
        ui.painter().rect_filled(
            rect,
            0.0,
            egui::Color32::from_rgba_unmultiplied(5, 20, 23, 245),
        );
        ui.painter()
            .rect_stroke(rect, 0.0, (1.0, TEXT), egui::StrokeKind::Inside);
    }
    frame.record(
        "window.UserData",
        "ui.screen-tree",
        UiNodeKind::Window,
        USER_DATA_WINDOW,
        Vec::new(),
        Some("screen_input_capture"),
    );
    frame.interactive_rects.push(rect);
    source_close(ui, frame, assets, (605.0, 222.0));
}

fn source_close(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    position: (f32, f32),
) {
    let source_rect = (position.0, position.1, 15.0, 15.0);
    let rect = frame.rect(source_rect.0, source_rect.1, source_rect.2, source_rect.3);
    let response = frame.interact(ui, "window.UserData.close", rect);
    if let Some(uri) = assets.image_frame(
        "close-button",
        usize::from(response.is_pointer_button_down_on()),
    ) {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(rect.size())
            .paint_at(ui, rect);
    }
    if response.clicked() {
        frame.events.push(UiEvent::CloseWindow(WindowId::UserData));
    }
    frame.record(
        "window.UserData.close",
        "window.UserData",
        UiNodeKind::Button,
        source_rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
}
fn nearby(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    state: &ViewState,
) {
    let Some(data) = &state.nearby else { return };
    let scroll_id = egui::Id::new("social.nearby.scroll");
    let max_scroll = data.players.len().saturating_sub(20);
    let mut scroll = ui
        .ctx()
        .data_mut(|d| d.get_temp::<usize>(scroll_id).unwrap_or(0))
        .min(max_scroll);
    let list_rect = frame.rect(521.0, 80.0, 119.0, 20.0 * 14.0);
    let wheel = ui.input(|i| {
        i.pointer
            .hover_pos()
            .filter(|p| list_rect.contains(*p))
            .map(|_| i.smooth_scroll_delta.y)
            .unwrap_or(0.0)
    });
    if wheel > 0.0 {
        scroll = scroll.saturating_sub(1);
    } else if wheel < 0.0 {
        scroll = (scroll + 1).min(max_scroll);
    }
    ui.ctx().data_mut(|d| d.insert_temp(scroll_id, scroll));
    for (visible_idx, (index, value)) in data
        .players
        .iter()
        .enumerate()
        .skip(scroll)
        .take(20)
        .enumerate()
    {
        row(
            ui,
            frame,
            &format!("nearby.player.{index}"),
            (521.0, 80.0 + visible_idx as f32 * 14.0, 119.0, 14.0),
            &value.name,
            value.selected,
            UiEvent::SelectNearby(index),
        );
    }
    for (index, (label, event)) in [
        ("组队", Some(UiEvent::Social(SocialAct::Team))),
        ("交易", Some(UiEvent::Social(SocialAct::Trade))),
        ("好友", Some(UiEvent::Social(SocialAct::Friend))),
        ("跟随", Some(UiEvent::Social(SocialAct::Follow))),
        ("资料", Some(UiEvent::Social(SocialAct::Profile))),
        ("私聊", Some(UiEvent::Social(SocialAct::Whisper))),
        ("属性", Some(UiEvent::Social(SocialAct::Attributes))),
        ("装备", Some(UiEvent::Social(SocialAct::Equipment))),
        ("帮派", Some(UiEvent::Social(SocialAct::Guild))),
        ("看摊", Some(UiEvent::Social(SocialAct::Stall))),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = (660.0, 68.0 + index as f32 * 30.0, 98.0, 20.0);
        source_nearby_action(
            ui,
            frame,
            assets,
            &format!("nearby.action.{index}"),
            "window.Nearby",
            rect,
            xlqy_core::i18n::tr_ui(label), // keys elsewhere: translated for display only
            event,
        );
    }
}
fn team(ui: &mut egui::Ui, frame: &mut ScreenFrame<'_>, assets: &ScreenAssets, state: &ViewState) {
    let Some(data) = &state.team else { return };
    let scroll_id = egui::Id::new("social.team.nearby.scroll");
    let max_scroll = data.nearby.len().saturating_sub(14);
    let mut scroll = ui
        .ctx()
        .data_mut(|d| d.get_temp::<usize>(scroll_id).unwrap_or(0))
        .min(max_scroll);
    let list_rect = frame.rect(520.0, 78.0, 120.0, 14.0 * 14.0);
    let wheel = ui.input(|i| {
        i.pointer
            .hover_pos()
            .filter(|p| list_rect.contains(*p))
            .map(|_| i.smooth_scroll_delta.y)
            .unwrap_or(0.0)
    });
    if wheel > 0.0 {
        scroll = scroll.saturating_sub(1);
    } else if wheel < 0.0 {
        scroll = (scroll + 1).min(max_scroll);
    }
    ui.ctx().data_mut(|d| d.insert_temp(scroll_id, scroll));
    for (visible_idx, (index, value)) in data
        .nearby
        .iter()
        .enumerate()
        .skip(scroll)
        .take(14)
        .enumerate()
    {
        row(
            ui,
            frame,
            &format!("team.nearby.{index}"),
            (520.0, 78.0 + visible_idx as f32 * 14.0, 120.0, 14.0),
            &value.name,
            value.selected,
            UiEvent::SelectNearby(index),
        );
    }
    for (index, value) in data.members.iter().take(10).enumerate() {
        let label = match value.presence {
            Some(presence) => format!("{} {presence}", value.name),
            None => value.name.clone(),
        };
        row(
            ui,
            frame,
            &format!("team.member.{index}"),
            (652.0, 78.0 + index as f32 * 14.0, 120.0, 14.0),
            &label,
            value.selected,
            UiEvent::SelectTeamMember(index),
        );
    }
    for (index, (label, event)) in [
        (xlqy_core::tr!("新建队伍"), UiEvent::TeamAction(TeamAct::New)),
        (xlqy_core::tr!("踢出队伍"), UiEvent::TeamAction(TeamAct::Kick)),
        (xlqy_core::tr!("移交队长"), UiEvent::TeamAction(TeamAct::Transfer)),
        (xlqy_core::tr!("离开队伍"), UiEvent::TeamAction(TeamAct::Leave)),
        (xlqy_core::tr!("邀请加入"), UiEvent::TeamAction(TeamAct::Invite)),
        (xlqy_core::tr!("查看属性"), UiEvent::TeamAction(TeamAct::InspectAttributes)),
        (xlqy_core::tr!("查看座标"), UiEvent::TeamAction(TeamAct::Locate)),
        (xlqy_core::tr!("查看装备"), UiEvent::TeamAction(TeamAct::InspectEquipment)),
    ]
    .into_iter()
    .enumerate()
    {
        let col = index % 2;
        let row = index / 2;
        source_action(
            ui,
            frame,
            assets,
            &format!("team.action.{index}"),
            "window.Team",
            (
                650.0 + col as f32 * 62.0,
                223.0 + row as f32 * 19.0,
                60.0,
                18.0,
            ),
            label,
            event,
        );
    }
    text(
        ui,
        frame,
        "team.item-mode.title",
        "window.Team",
        (520.0, 284.0, 100.0, 16.0),
        xlqy_core::tr!("物品分配"),
        TEXT,
    );
    for (index, mode) in [
        TeamItemMode::Personal,
        TeamItemMode::Free,
        TeamItemMode::RoundRobin,
    ]
    .into_iter()
    .enumerate()
    {
        mode_option(
            ui,
            frame,
            assets,
            &format!("team.item-mode.{index}"),
            (548.0, 306.0 + index as f32 * 20.0, 90.0, 14.0),
            mode.label(),
            data.item_mode == mode,
            data.is_leader,
            UiEvent::TeamItemMode(mode),
        );
    }
    text(
        ui,
        frame,
        "team.exp-mode.title",
        "window.Team",
        (660.0, 304.0, 100.0, 16.0),
        xlqy_core::tr!("经验分配"),
        TEXT,
    );
    for (index, mode) in [TeamExpMode::Exclusive, TeamExpMode::Shared]
        .into_iter()
        .enumerate()
    {
        mode_option(
            ui,
            frame,
            assets,
            &format!("team.exp-mode.{index}"),
            (679.0, 327.0 + index as f32 * 20.0, 90.0, 14.0),
            mode.label(),
            data.exp_mode == mode,
            data.is_leader,
            UiEvent::TeamExpMode(mode),
        );
    }
}
fn friend(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    _assets: &ScreenAssets,
    state: &ViewState,
) {
    let Some(data) = &state.friend else { return };
    let tabs = [
        (xlqy_core::tr!("好友"), FriendTab::Friends, 213.0),
        (
            xlqy_core::tr!("仇人"),
            FriendTab::Enemies,
            if data.tab == FriendTab::Friends {
                457.0
            } else {
                229.0
            },
        ),
        (
            xlqy_core::tr!("屏蔽"),
            FriendTab::Blocked,
            if data.tab == FriendTab::Blocked {
                245.0
            } else {
                473.0
            },
        ),
    ];
    for (index, (label, tab, y)) in tabs.into_iter().enumerate() {
        friend_action(
            ui,
            frame,
            _assets,
            &format!("friend.tab.{index}"),
            "window.Friend",
            (693.0, y, 104.0, 16.0),
            label,
            UiEvent::FriendTab(tab),
        );
    }
    let list_y = match data.tab {
        FriendTab::Friends => 230.0,
        FriendTab::Enemies => 246.0,
        FriendTab::Blocked => 262.0,
    };
    let visible = data
        .entries
        .iter()
        .skip(data.scroll_start)
        .take(19)
        .collect::<Vec<_>>();
    for (visible_index, value) in visible.iter().enumerate() {
        friend_row::friend_row(
            ui,
            frame,
            &format!("friend.entry.{}", value.source_index),
            (694.0, list_y + visible_index as f32 * 12.0, 87.0, 12.0),
            value,
            value.selected,
            if data.tab == FriendTab::Friends && value.online {
                UiEvent::FriendInspect(value.source_index)
            } else {
                UiEvent::SelectFriend(value.source_index)
            },
        );
    }
    if let Some(line) = source_list_box::scrollbar(
        ui,
        frame,
        SourceListBox {
            id: "friend",
            parent: "window.Friend",
            rect: (693.0, list_y, 103.0, 228.0),
            line_height: 12.0,
            line_index: data.scroll_start,
            item_count: data.total_entries,
        },
    ) {
        frame.events.push(UiEvent::FriendScroll(line));
    }
    for (index, (label, event, x)) in [
        (xlqy_core::tr!("添加"), UiEvent::FriendAdd, 693.0),
        (xlqy_core::tr!("删除"), UiEvent::FriendDelete, 745.0),
    ]
    .into_iter()
    .enumerate()
    {
        friend_action(
            ui,
            frame,
            _assets,
            &format!("friend.action.{index}"),
            "window.Friend",
            (x, 490.0, 52.0, 16.0),
            label,
            event,
        );
    }
    if data.tab == FriendTab::Friends {
        friend_row::selected_side_note(ui, frame, data, list_y);
    }
}

fn friend_action(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    id: &str,
    parent: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    event: UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    let pressed = usize::from(response.is_pointer_button_down_on());
    let (uri, paint_width) = if rect.2 > 52.0 {
        (
            assets
                .image_frame("friend-large-button", pressed)
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    format!("assets/ui/friend/images/large-button_f{pressed:03}.png")
                }),
            103.0,
        )
    } else {
        (
            format!("assets/ui/character-team/images/small-button_f{pressed:03}.png"),
            51.0,
        )
    };
    let uri = crate::static_asset_url(&uri);
    let paint_rect = frame.rect(rect.0, rect.1, paint_width, 16.0);
    egui::Image::from_uri(uri)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(paint_rect.size())
        .paint_at(ui, paint_rect);
    let x = rect.0 + (rect.2 - source_text::width(label)) * 0.5;
    text(
        ui,
        frame,
        &format!("{id}.label"),
        id,
        (x, rect.1 + 2.0, rect.2, 12.0),
        label,
        egui::Color32::from_rgb(250, 250, 250),
    );
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
}
fn userdata(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    state: &ViewState,
    world: &crate::ui::WorldSnapshot,
) {
    let Some(data) = &state.user_data else { return };
    match data.inspection_kind {
        TeamInspectionKind::Attributes | TeamInspectionKind::Coordinates => {
            see_state(ui, frame, data);
            return;
        }
        TeamInspectionKind::Equipment => {
            see_items(ui, frame, data, world);
            return;
        }
        TeamInspectionKind::Unspecified => {}
    }
    let gender = match data.gender {
        crate::ui::Gender::Male => "male",
        crate::ui::Gender::Female => "female",
    };
    let portrait = crate::screen_ui::character::portrait_uri(gender, data.portrait);
    let portrait_rect = frame.rect(194.0, 232.0, 100.0, 125.0);
    egui::Image::from_uri(portrait)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(portrait_rect.size())
        .paint_at(ui, portrait_rect);
    frame.record(
        "userdata.portrait",
        "window.UserData",
        UiNodeKind::Image,
        (194.0, 232.0, 100.0, 125.0),
        Vec::new(),
        None,
    );

    let consort = if data.source.married {
        xlqy_core::tr!("配偶")
    } else {
        xlqy_core::tr!("情侣")
    };
    for (key, rect, value) in [
        ("label.name", (313.0, 242.0, 34.0, 13.0), xlqy_core::tr!("昵称").to_string()),
        ("name", (352.0, 242.0, 86.0, 13.0), data.name.clone()),
        (
            "label.favor",
            (460.0, 242.0, 34.0, 13.0),
            xlqy_core::tr!("好感").to_string(),
        ),
        ("favor", (499.0, 242.0, 86.0, 13.0), data.favor.to_string()),
        (
            "label.level",
            (313.0, 265.0, 34.0, 13.0),
            xlqy_core::tr!("等级").to_string(),
        ),
        ("level", (352.0, 265.0, 86.0, 13.0), data.level.to_string()),
        ("label.fame", (460.0, 265.0, 34.0, 13.0), xlqy_core::tr!("声望").to_string()),
        ("fame", (499.0, 265.0, 86.0, 13.0), data.fame.to_string()),
        (
            "label.partner",
            (313.0, 288.0, 34.0, 13.0),
            consort.to_string(),
        ),
        ("partner", (352.0, 288.0, 86.0, 13.0), data.partner.clone()),
        ("label.prof", (460.0, 288.0, 34.0, 13.0), xlqy_core::tr!("职业").to_string()),
        ("prof", (499.0, 288.0, 86.0, 13.0), xlqy_core::i18n::tr_ui(&data.prof).into()),
        (
            "label.guild",
            (313.0, 311.0, 34.0, 13.0),
            xlqy_core::tr!("帮派").to_string(),
        ),
        ("guild", (352.0, 311.0, 86.0, 13.0), data.guild.clone()),
        (
            "label.relation",
            (460.0, 311.0, 60.0, 12.0),
            xlqy_core::tr!("关系").to_string(),
        ),
        (
            "relation",
            (499.0, 311.0, 86.0, 12.0),
            data.relation.clone(),
        ),
        (
            "label.location",
            (313.0, 335.0, 48.0, 12.0),
            xlqy_core::tr!("位置").to_string(),
        ),
        (
            "location",
            (352.0, 335.0, 108.0, 12.0),
            data.location.clone(),
        ),
    ] {
        text(
            ui,
            frame,
            &format!("userdata.{key}"),
            "window.UserData",
            rect,
            &value,
            TEXT,
        );
    }
}

fn see_state(ui: &egui::Ui, frame: &mut ScreenFrame<'_>, data: &crate::ui::UserDataView) {
    let source = &data.source;
    let gender = match source.gender {
        crate::ui::Gender::Male => "male",
        crate::ui::Gender::Female => "female",
    };
    let portrait = crate::screen_ui::character::portrait_uri(gender, source.portrait);
    let portrait_rect = frame.rect(20.0, 51.0, 100.0, 125.0);
    egui::Image::from_uri(portrait)
        .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
        .fit_to_exact_size(portrait_rect.size())
        .paint_at(ui, portrait_rect);
    frame.record(
        "team.inspect-state.portrait",
        "window.UserData",
        UiNodeKind::Image,
        (20.0, 51.0, 100.0, 125.0),
        Vec::new(),
        None,
    );

    let identity = [
        ("name", (168.0, 55.0, 108.0, 12.0), source.name.clone()),
        (
            "profession",
            (169.0, 73.0, 108.0, 12.0),
            xlqy_core::i18n::tr_ui(&source.prof).to_owned(),
        ),
        (
            "level",
            (168.0, 91.0, 108.0, 12.0),
            format!(
                "{}[{}]",
                source.level,
                ascension_title(source.asc_class, source.asc_path)
            ),
        ),
        ("exp", (168.0, 109.0, 108.0, 12.0), source.exp.to_string()),
        (
            "numen",
            (168.0, 127.0, 108.0, 12.0),
            source.numen.to_string(),
        ),
        (
            "fame",
            (168.0, 145.0, 108.0, 12.0),
            format!("{}[PK：{}]", source.fame, source.honor),
        ),
        (
            "rank",
            (168.0, 163.0, 108.0, 12.0),
            if source.rank > 0 {
                xlqy_core::tr!("全区第{}名", source.rank)
            } else {
                xlqy_core::tr!("没有排名").into()
            },
        ),
        (
            "flower",
            (168.0, 181.0, 108.0, 12.0),
            if source.flower.is_empty() {
                String::new()
            } else {
                crate::screen_ui::character::model::rota_title(&source.flower, source.gender)
            },
        ),
        (
            "partner",
            (168.0, 199.0, 108.0, 12.0),
            source.partner.clone(),
        ),
        (
            "favor",
            (168.0, 217.0, 108.0, 12.0),
            source.favor.to_string(),
        ),
        (
            "master",
            (168.0, 235.0, 108.0, 12.0),
            if source.master.is_empty() {
                source.prentice.clone()
            } else {
                source.master.clone()
            },
        ),
    ];
    for (key, rect, value) in identity {
        text(
            ui,
            frame,
            &format!("team.inspect-state.{key}"),
            "window.UserData",
            rect,
            &value,
            TEXT,
        );
    }
    for (key, rect, value) in [
        (
            "consort-label",
            (135.0, 199.0, 32.0, 12.0),
            if source.married { xlqy_core::tr!("配偶") } else { xlqy_core::tr!("情侣") },
        ),
        (
            "teacher-label",
            (135.0, 235.0, 32.0, 12.0),
            if source.master.is_empty() && !source.prentice.is_empty() {
                xlqy_core::tr!("徒弟")
            } else {
                xlqy_core::tr!("师傅")
            },
        ),
    ] {
        text(
            ui,
            frame,
            &format!("team.inspect-state.{key}"),
            "window.UserData",
            rect,
            value,
            TEXT,
        );
    }
    let primary = [source.strength, source.celerity, source.body, source.soul];
    for (index, value) in primary.into_iter().enumerate() {
        text(
            ui,
            frame,
            &format!("team.inspect-state.primary.{index}"),
            "window.UserData",
            (60.0, 185.0 + index as f32 * 18.0, 66.0, 12.0),
            &value.to_string(),
            TEXT,
        );
    }
    for (index, value) in [
        source.base_pts.to_string(),
        source.accuracy.to_string(),
        source.dodge.to_string(),
        format!("{}/{}", source.life[0], source.life[1]),
        format!("{}/{}", source.thew[0], source.thew[1]),
        format!("{}/{}", source.mana[0], source.mana[1]),
    ]
    .into_iter()
    .enumerate()
    {
        text(
            ui,
            frame,
            &format!("team.inspect-state.resource.{index}"),
            "window.UserData",
            (60.0, 275.0 + index as f32 * 18.0, 66.0, 12.0),
            &value,
            TEXT,
        );
    }
    for (index, value) in [
        format!(
            "{}/{}",
            wu_xing_name(source.attack_wu_xing),
            wu_xing_name(source.defend_wu_xing)
        ),
        format!("{}/{}", source.phys[0], source.phys[1]),
        format!("{}/{}", source.magic[0], source.magic[1]),
        format!("{}/{}", source.fire[0], source.fire[1]),
        format!("{}/{}", source.thunder[0], source.thunder[1]),
        format!("{}/{}", source.ice[0], source.ice[1]),
        format!("{}/{}", source.poison[0], source.poison[1]),
    ]
    .into_iter()
    .enumerate()
    {
        text(
            ui,
            frame,
            &format!("team.inspect-state.combat.{index}"),
            "window.UserData",
            (200.0, 257.0 + index as f32 * 18.0, 90.0, 12.0),
            &value,
            TEXT,
        );
    }
    if data.inspection_kind == TeamInspectionKind::Coordinates {
        text(
            ui,
            frame,
            "team.inspect-state.coordinates",
            "window.UserData",
            (20.0, 393.0, 270.0, 12.0),
            &format!("{} ({}, {})", source.location, source.x, source.y),
            TEXT,
        );
    }
}

fn ascension_title(class: u8, path: u8) -> &'static str {
    const IMMORTAL: [&str; 6] = ["剑侠", "剑仙", "地仙", "天仙", "神仙", "神仙"];
    const DEMON: [&str; 6] = ["剑侠", "剑魔", "地魔", "天魔", "神魔", "神魔"];
    let index = usize::from(class).min(5);
    // Identity keys of the source tables; translated for display only.
    xlqy_core::i18n::tr_ui(if path == 2 { DEMON[index] } else { IMMORTAL[index] })
}

fn wu_xing_name(value: i64) -> &'static str {
    match value {
        1 => xlqy_core::tr!("金"),
        2 => xlqy_core::tr!("木"),
        3 => xlqy_core::tr!("水"),
        4 => xlqy_core::tr!("火"),
        5 => xlqy_core::tr!("土"),
        _ => xlqy_core::tr!("无"),
    }
}

fn row(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    selected: bool,
    event: UiEvent,
) {
    let response = frame.interact(ui, id, frame.rect(rect.0, rect.1, rect.2, rect.3));
    if selected {
        ui.painter().rect_filled(
            frame.rect(rect.0, rect.1, rect.2, rect.3),
            0.0,
            egui::Color32::from_rgba_unmultiplied(51, 140, 191, 89),
        );
    }
    if response.clicked() {
        frame.events.push(event);
    }
    text(
        ui,
        frame,
        &format!("{id}.label"),
        id,
        (rect.0 + 4.0, rect.1 + 3.0, rect.2 - 8.0, 12.0),
        label,
        TEXT,
    );
    frame.record(
        id,
        "ui.social",
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
}
fn source_nearby_action(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    id: &str,
    parent: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    event: Option<UiEvent>,
) {
    let painted = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let response = frame.interact(ui, id, painted);
    if let Some(uri) = assets.image_frame(
        "nearby-button",
        usize::from(response.is_pointer_button_down_on()),
    ) {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(painted.size())
            .paint_at(ui, painted);
    }
    // The rows are identity keys (组队/交易/…/看摊); show the session's text.
    let label = xlqy_core::i18n::tr_ui(label);
    let x = rect.0 + (rect.2 - source_text::width(label)) * 0.5;
    text(
        ui,
        frame,
        &format!("{id}.label"),
        id,
        (x, rect.1 + 4.0, rect.2, 12.0),
        label,
        TEXT,
    );
    let interaction = event.is_some().then_some("typed_ui_event");
    if response.clicked() {
        if let Some(event) = event {
            frame.events.push(event);
        }
    }
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        rect,
        Vec::new(),
        interaction,
    );
}
fn source_action(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    id: &str,
    parent: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    event: UiEvent,
) {
    let painted = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let response = frame.interact(ui, id, painted);
    if let Some(uri) = assets.image_frame(
        "team-button",
        usize::from(response.is_pointer_button_down_on()),
    ) {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .fit_to_exact_size(painted.size())
            .paint_at(ui, painted);
    }
    let x = rect.0 + (rect.2 - source_text::width(label)) * 0.5;
    text(
        ui,
        frame,
        &format!("{id}.label"),
        id,
        (x, rect.1 + 4.0, rect.2, 12.0),
        label,
        TEXT,
    );
    if response.clicked() {
        frame.events.push(event);
    }
    frame.record(
        id,
        parent,
        UiNodeKind::Button,
        rect,
        Vec::new(),
        Some("typed_ui_event"),
    );
}
fn mode_option(
    ui: &mut egui::Ui,
    frame: &mut ScreenFrame<'_>,
    assets: &ScreenAssets,
    id: &str,
    rect: (f32, f32, f32, f32),
    label: &str,
    selected: bool,
    enabled: bool,
    event: UiEvent,
) {
    let hit = frame.rect(rect.0, rect.1, rect.2, rect.3);
    let response = enabled.then(|| frame.interact(ui, id, hit));
    let box_rect = frame.rect(rect.0, rect.1 + 1.0, 12.0, 12.0);
    if let Some(uri) = assets.image_frame("check-button", usize::from(selected)) {
        egui::Image::from_uri(uri)
            .texture_options(crate::screen_ui::root::sampling::ui_texture_options())
            .tint(if enabled {
                egui::Color32::WHITE
            } else {
                egui::Color32::GRAY
            })
            .fit_to_exact_size(box_rect.size())
            .paint_at(ui, box_rect);
    }
    if response.is_some_and(|response| response.clicked()) {
        frame.events.push(event);
    }
    frame.record(
        id,
        "window.Team",
        UiNodeKind::Button,
        rect,
        Vec::new(),
        enabled.then_some("typed_ui_event"),
    );
    frame.record(
        format!("{id}.label"),
        id,
        UiNodeKind::Text,
        (rect.0 + 17.0, rect.1, rect.2 - 17.0, 12.0),
        vec![UiPaintTrace::Text {
            value: label.to_owned(),
            role: "source_baked_label".into(),
            font_size_centi: 1200,
            color: "#e5ddbc".into(),
        }],
        None,
    );
}
pub(super) fn text(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    id: &str,
    parent: &str,
    rect: (f32, f32, f32, f32),
    value: &str,
    color: egui::Color32,
) {
    let value = source_text::ellipsize(value, rect.2);
    let size = source_text::paint(
        ui,
        frame.plane,
        frame.rect(rect.0, rect.1, rect.2, rect.3).min,
        &[(&value, color)],
    );
    frame.record(
        id,
        parent,
        UiNodeKind::Text,
        rect,
        vec![UiPaintTrace::Text {
            value: value.clone(),
            role: "social.value".into(),
            font_size_centi: 1200,
            color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
        }],
        None,
    );
    frame.observe_text(id, &value, 12.0, size);
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
