//! Extended vending, feedback, XLQY 3.0, guild, friend, and team commands.

use xlqy_app::{ClientCommand, FriendRelationKind, GuildDecision};
use xlqy_core::v3_ui::V3ActionRequest;
use xlqy_core::VendingCommand;

use crate::WebClient;

impl WebClient {
    pub(crate) fn vending_cmd(
        &mut self,
        cmd_code: u8,
        target_id: String,
        slot: u8,
        unit_price: u64,
        advertisement: String,
    ) {
        let command = match cmd_code {
            1 => VendingCommand::SetAdvertisement,
            2 => VendingCommand::Start,
            3 => VendingCommand::Stop,
            4 => VendingCommand::View,
            5 => VendingCommand::SetPrice,
            6 => VendingCommand::Buy,
            7 => VendingCommand::ViewWords,
            8 => VendingCommand::PostWord,
            9 => VendingCommand::DeleteWord,
            _ => return,
        };
        self.send_command(&ClientCommand::Vending {
            command,
            target_id,
            slot,
            unit_price,
            advertisement,
        });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn vending_buy(
        &mut self,
        seller_id: String,
        slot: u8,
        quantity: u16,
        expected_unit_price: u64,
    ) {
        self.send_command(&ClientCommand::BuyVendingItem {
            seller_id,
            slot,
            quantity: quantity.max(1),
            expected_unit_price,
        });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn vending_view_nearby(&mut self, index: u32) {
        let Some(target) = self
            .world()
            .and_then(|w| xlqy_core::nearby_players(w).into_iter().nth(index as usize))
        else {
            self.game.notice(xlqy_core::tr!("附近没有这名玩家"));
            self.revision = self.revision.wrapping_add(1);
            return;
        };
        self.vending_cmd(4, target.id.clone(), 0, 0, String::new());
        self.vending_cmd(7, target.id, 0, 0, String::new());
    }

    pub(crate) fn vending_stage_bag(&mut self, bag_slot: u16, unit_price: u64) {
        let Some(world) = self.world() else {
            return;
        };
        let free_sale = (0u8..20).find(|&s| {
            !world
                .sale
                .iter()
                .any(|item| item.i == i64::from(s) && !item.name.is_empty())
        });
        let Some(sale_slot) = free_sale else {
            self.game.notice(xlqy_core::tr!("摊位已满"));
            self.revision = self.revision.wrapping_add(1);
            return;
        };
        self.send_command(&ClientCommand::MoveItem {
            from_container: 1,
            from: bag_slot,
            to_container: 6,
            to: u16::from(sale_slot),
        });
        if unit_price > 0 {
            self.send_command(&ClientCommand::Vending {
                command: VendingCommand::SetPrice,
                target_id: String::new(),
                slot: sale_slot,
                unit_price,
                advertisement: String::new(),
            });
        }
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn vending_unstage(&mut self, sale_slot: u8) {
        let Some(world) = self.world() else {
            return;
        };
        let free_bag = (0u16..xlqy_core::BAG_SLOT_COUNT as u16).find(|&s| {
            !world
                .bag
                .iter()
                .any(|item| item.i == i64::from(s) && !item.name.is_empty())
        });
        let Some(bag_slot) = free_bag else {
            self.game.notice(xlqy_core::tr!("背包已满"));
            self.revision = self.revision.wrapping_add(1);
            return;
        };
        self.send_command(&ClientCommand::MoveItem {
            from_container: 6,
            from: u16::from(sale_slot),
            to_container: 1,
            to: bag_slot,
        });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn feedback_send(&mut self, text: String) {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            self.game.notice(xlqy_core::tr!("请写 1 到 500 个字"));
            self.revision = self.revision.wrapping_add(1);
            return;
        }
        let details = self
            .world()
            .map(|w| {
                format!(
                    "web-lite | {} Lv.{} | {}",
                    w.char.prof, w.char.level, w.char.map
                )
            })
            .unwrap_or_else(|| "web-lite".into());
        self.send_command(&ClientCommand::Feedback(
            xlqy_core::feedback::FeedbackRequest {
                text: trimmed.chars().take(xlqy_core::feedback::MAX_CHARS).collect(),
                details,
            },
        ));
        self.game.feedback_answer = None;
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn receive_feedback_frame(&mut self, frame: &[u8]) {
        if let Some(answer) = xlqy_wire::decode_feedback_frame(frame) {
            let msg = answer.message().to_owned();
            self.game.feedback_answer = Some(msg.clone());
            self.game.notice(msg);
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub(crate) fn receive_v3_frame(&mut self, frame: &[u8]) {
        match xlqy_wire::decode_v3_frame(frame) {
            Some(mut state) => {
                let prev_seq = self.game.v3.as_ref().map_or(0, |s| s.state_seq);
                state.state_seq = prev_seq.wrapping_add(1);
                if !state.message.is_empty() {
                    self.game.notice(state.message.clone());
                }
                self.game.v3 = Some(state);
            }
            None => {
                self.game.v3 = None;
                self.rejected_frames += 1;
                self.game.notice(xlqy_core::tr!("地图信息读取失败，请刷新"));
            }
        }
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn v3_send(&mut self, action: V3ActionRequest) {
        self.send_command(&ClientCommand::V3(action));
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn guild_extra(&mut self, kind: &str, a: String, b: String) {
        self.game.guild_request_id = self.game.guild_request_id.wrapping_add(1);
        let id = self.game.guild_request_id;
        let expected_revision = self.world().map_or(0, |w| w.guild.revision);
        let cmd = match kind {
            "create" => {
                if a.trim().is_empty() {
                    self.game.notice(xlqy_core::tr!("请填写帮派名称"));
                    return;
                }
                ClientCommand::GuildCreate {
                    client_request_id: id,
                    expected_revision,
                    name: a.trim().to_owned(),
                }
            }
            "apply" => {
                if a.trim().is_empty() {
                    self.game.notice(xlqy_core::tr!("请填写对方名字"));
                    return;
                }
                ClientCommand::GuildApply {
                    client_request_id: id,
                    expected_revision,
                    officer: a.trim().to_owned(),
                }
            }
            "inspect" => ClientCommand::GuildInspect {
                client_request_id: id,
                target: a.trim().to_owned(),
            },
            "dissolve" => {
                let reason = if b.trim().is_empty() {
                    xlqy_core::tr!("解散帮派").to_owned()
                } else {
                    b.trim().to_owned()
                };
                ClientCommand::GuildDissolve {
                    client_request_id: id,
                    expected_revision,
                    reason,
                }
            }
            _ => {
                let _ = GuildDecision::Accept;
                return;
            }
        };
        self.send_command(&cmd);
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn friend_extra(&mut self, name: String, kind: u8, present: bool) {
        let trimmed = name.trim().to_owned();
        if trimmed.is_empty() {
            self.game.notice(xlqy_core::tr!("请填写对方名字"));
            return;
        }
        let cmd = match kind {
            0 => ClientCommand::FriendInspect { name: trimmed },
            1 => ClientCommand::FriendRelationSet {
                name: trimmed,
                kind: FriendRelationKind::Enemy,
                present,
            },
            2 => ClientCommand::FriendRelationSet {
                name: trimmed,
                kind: FriendRelationKind::Blocked,
                present,
            },
            _ => return,
        };
        self.send_command(&cmd);
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn team_extra(&mut self, kind: u8, arg: String, mode: u8) {
        use xlqy_app::TeamCommand;
        let cmd = match kind {
            0 => TeamCommand::Apply {
                leader: arg.trim().to_owned(),
            },
            1 => TeamCommand::SetExpMode { mode },
            2 => TeamCommand::SetItemMode { mode },
            3 => TeamCommand::InspectAttributes {
                target: arg.trim().to_owned(),
            },
            4 => TeamCommand::InspectCoordinates {
                target: arg.trim().to_owned(),
            },
            5 => TeamCommand::InspectEquipment {
                target: arg.trim().to_owned(),
            },
            _ => return,
        };
        self.send_command(&ClientCommand::Team(cmd));
        self.revision = self.revision.wrapping_add(1);
    }
}
