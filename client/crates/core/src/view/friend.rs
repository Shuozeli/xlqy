//! 好友窗 (Friend.cpp) projection: tabs, source-order regrouping and the
//! 客户端在线 / 网页端在线 presence of each online friend.
use super::{FriendTab, UiModel, WindowId, WorldSnapshot};

#[derive(Clone, PartialEq, Debug)]
pub struct FriendEntry {
    /// Index in the authoritative relation vector. Rendering may regroup
    /// online friends, but commands must still address the same identity.
    pub source_index: usize,
    pub name: String,
    pub level: i64,
    pub online: bool,
    pub favor: i64,
    pub other_favor: i64,
    pub unread: bool,
    pub selected: bool,
    /// 客户端在线 / 网页端在线 while online; `None` keeps the offline display.
    pub presence: Option<&'static str>,
}
#[derive(Clone, PartialEq, Debug)]
pub struct FriendView {
    pub tab: FriendTab,            // 好友/仇人/屏蔽 (typed)
    pub tabs: Vec<String>,         // ["好友","仇人","屏蔽"] (显示标签)
    pub entries: Vec<FriendEntry>, // 当前 tab 的列表
    pub selected: usize,
    pub scroll_start: usize,
    pub total_entries: usize,
    /// 看好友: 选中项的好感 (好友 tab 有意义); None = 未显示
    pub favor: Option<i64>,
}
pub(super) fn build_friend(model: &UiModel, w: &WorldSnapshot) -> FriendView {
    let ws = model.win(WindowId::Friend);
    let sel = ws.map_or(0, |ws| ws.selected);
    let tab_idx = ws.map_or(0, |ws| ws.tab);
    let list = match tab_idx {
        1 => &w.enemies,
        2 => &w.blocked,
        _ => &w.friends,
    };
    let mut entries: Vec<FriendEntry> = Vec::with_capacity(list.len());
    for (i, f) in list.iter().enumerate() {
        let entry = FriendEntry {
            source_index: i,
            name: f.name.clone(),
            level: f.level,
            online: f.online,
            favor: f.favor,
            other_favor: f.other_favor,
            unread: f.unread,
            selected: i == sel,
            presence: f.online_client.indicator(f.online),
        };
        // Friend.cpp calls AddHead for online friends and AddTail for offline
        // friends. Enemies and blocked names retain their source order.
        if tab_idx == 0 && f.online {
            entries.insert(0, entry);
        } else {
            entries.push(entry);
        }
    }
    let favor = entries
        .iter()
        .find(|entry| entry.source_index == sel)
        .map(|entry| entry.favor);
    let total_entries = entries.len();
    // The original list box permits paging all the way to item_count (and can
    // therefore show a partially empty page); preserve that exact contract.
    let scroll_start = ws
        .map_or(0, |window| window.scroll.max(0.0) as usize)
        .min(total_entries);
    FriendView {
        tab: FriendTab::from_idx(tab_idx),
        tabs: vec!["好友".into(), crate::tr!("仇人").into(), crate::tr!("屏蔽").into()],
        entries,
        selected: sel,
        scroll_start,
        total_entries,
        favor,
    }
}
