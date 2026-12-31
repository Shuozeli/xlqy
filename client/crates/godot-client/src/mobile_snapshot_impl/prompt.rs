//! The question on the screen.

use serde_json::{json, Value};

use super::text::strip_color_tags;
use crate::ui;

pub(crate) fn project_prompt(model: &ui::UiModel, view: &ui::ViewState) -> Option<Value> {
    if let Some(sp) = &view.server_prompt {
        return Some(match sp {
            ui::ServerPromptView::TeamInvitation { leader } => json!({
                "kind": "server_invite",
                "subKind": "team_invite",
                "target": leader,
                "title": "组队邀请",
                "msg": format!("{leader} 邀请你加入队伍"),
            }),
            ui::ServerPromptView::TeamApplication { applicant } => json!({
                "kind": "server_invite",
                "subKind": "team_apply",
                "target": applicant,
                "title": "入队申请",
                "msg": format!("{applicant} 申请加入你的队伍"),
            }),
            ui::ServerPromptView::FriendInvitation { requester } => json!({
                "kind": "server_invite",
                "subKind": "friend_invite",
                "target": requester,
                "title": "好友申请",
                "msg": format!("{requester} 请求添加你为好友"),
            }),
            ui::ServerPromptView::TradeInvitation { requester_name } => json!({
                "kind": "server_invite",
                "subKind": "trade_invite",
                "target": requester_name,
                "title": "交易请求",
                "msg": format!("{requester_name} 请求与你进行交易"),
            }),
            ui::ServerPromptView::GuildInvitation {
                guild_name,
                inviter,
            } => json!({
                "kind": "server_invite",
                "subKind": "guild_invite",
                "target": guild_name,
                "title": "帮派邀请",
                "msg": format!("{inviter} 邀请你加入帮派「{guild_name}」"),
            }),
            ui::ServerPromptView::GuildApplication { applicant } => json!({
                "kind": "server_invite",
                "subKind": "guild_apply",
                "target": applicant,
                "title": "入帮申请",
                "msg": format!("{applicant} 申请加入本帮派"),
            }),
        });
    }
    match view.modal.as_ref()? {
        ui::ModalView::Dialogue => None,
        ui::ModalView::Confirm { msg, .. } => Some(json!({
            // A notice has nothing to refuse: the sheet shows 确定 alone.
            "kind": if matches!(model.modal, Some(ui::Modal::Notice { .. })) {
                "notice"
            } else {
                "confirm"
            },
            "title": "江湖提示",
            "msg": strip_color_tags(msg),
        })),
        ui::ModalView::Input { prompt, draft, .. } => Some(json!({
            "kind": "input",
            "title": "请输入",
            "msg": strip_color_tags(prompt),
            "draft": draft,
        })),
    }
}
