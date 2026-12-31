use super::Notice;
use crate::{ChatLine, SystemLineKind, WorldSnapshot};

impl Notice {
    pub fn text(self) -> &'static str {
        match self {
            Self::Started => crate::tr!("仙侣助手已经启动了！"),
            Self::Stopped => crate::tr!("仙侣助手已经停止了！"),
        }
    }
}

pub fn record(world: &mut WorldSnapshot, notice: Notice) -> bool {
    if world.char.name.is_empty() {
        return false;
    }
    crate::chat_route::push_capped_line(
        std::sync::Arc::make_mut(&mut world.chat_log),
        ChatLine {
            channel: crate::chat_channel::SYSTEM,
            text: notice.text().into(),
            system_kind: SystemLineKind::Assistant,
            ..Default::default()
        },
    );
    true
}
