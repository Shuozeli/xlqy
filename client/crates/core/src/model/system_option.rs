/// The 25 checkboxes in the selected Windows client's `Option.cpp`, kept in
/// source order so geometry, persistence and tests share one stable identity,
/// then the port's own 发送错误报告 (index 25, also read by the page's error
/// reporting from `xlqy.options`: client/web/observe/src/policy.js).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum SystemOption {
    SingleLineChat,
    StallAdvertisement,
    TradeEnabled,
    Sound,
    Music,
    TransparentMask,
    OverheadChat,
    SmoothScroll,
    CharacterLife,
    CharacterName,
    ItemName,
    GuildTitle,
    MinimapCoordinates,
    MinimapNpcs,
    FriendPresenceTip,
    HideNearbyPlayers,
    AutoMedicine,
    ConfirmItemSale,
    ItemAcquisitionTip,
    GoldAcquisitionTip,
    SystemLog,
    CloseWindowsOnMove,
    TransparentMap,
    ChatBackground,
    MinimapVisible,
    /// Not in the source: client error reports (default on).
    ErrorReports,
}

impl SystemOption {
    pub const ALL: [Self; 26] = [
        Self::SingleLineChat,
        Self::StallAdvertisement,
        Self::TradeEnabled,
        Self::Sound,
        Self::Music,
        Self::TransparentMask,
        Self::OverheadChat,
        Self::SmoothScroll,
        Self::CharacterLife,
        Self::CharacterName,
        Self::ItemName,
        Self::GuildTitle,
        Self::MinimapCoordinates,
        Self::MinimapNpcs,
        Self::FriendPresenceTip,
        Self::HideNearbyPlayers,
        Self::AutoMedicine,
        Self::ConfirmItemSale,
        Self::ItemAcquisitionTip,
        Self::GoldAcquisitionTip,
        Self::SystemLog,
        Self::CloseWindowsOnMove,
        Self::TransparentMap,
        Self::ChatBackground,
        Self::MinimapVisible,
        Self::ErrorReports,
    ];

    pub const fn index(self) -> usize {
        self as usize
    }

    /// The checkbox label in the UI language (`Option.cpp` order).
    pub fn label(self) -> &'static str {
        match self {
            Self::SingleLineChat => crate::tr!("单句聊天"),
            Self::StallAdvertisement => crate::tr!("点击摆摊广告"),
            Self::TradeEnabled => crate::tr!("交易开关"),
            Self::Sound => crate::tr!("音效开关"),
            Self::Music => crate::tr!("音乐开关"),
            Self::TransparentMask => crate::tr!("遮罩透明显示"),
            Self::OverheadChat => crate::tr!("头顶聊天显示"),
            Self::SmoothScroll => crate::tr!("平滑滚屏模式"),
            Self::CharacterLife => crate::tr!("人物生命显示"),
            Self::CharacterName => crate::tr!("人物名称显示"),
            Self::ItemName => crate::tr!("物品名称显示"),
            Self::GuildTitle => crate::tr!("帮派称号显示"),
            Self::MinimapCoordinates => crate::tr!("小地图坐标显示"),
            Self::MinimapNpcs => crate::tr!("小地图NPC显示"),
            Self::FriendPresenceTip => crate::tr!("好友上下线提示"),
            Self::HideNearbyPlayers => crate::tr!("隐藏周围玩家"),
            Self::AutoMedicine => crate::tr!("自动吃药开关"),
            Self::ConfirmItemSale => crate::tr!("卖出物品确认"),
            Self::ItemAcquisitionTip => crate::tr!("物品提示开关"),
            Self::GoldAcquisitionTip => crate::tr!("金钱提示开关"),
            Self::SystemLog => crate::tr!("系统消息栏开关"),
            Self::CloseWindowsOnMove => crate::tr!("移动关闭窗口"),
            Self::TransparentMap => crate::tr!("透明显示地图"),
            Self::ChatBackground => crate::tr!("聊天背景"),
            Self::MinimapVisible => crate::tr!("显示小地图"),
            Self::ErrorReports => crate::tr!("发送错误报告"),
        }
    }
}
