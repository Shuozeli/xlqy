//! Remaining gameplay systems exposed through `WebFacade`: 排行榜, 摆摊,
//! 生活技能/打造/修理, 物品锁定/绑定/宠物改名放生, 批量使用, 任务重置/提示,
//! 打坐, 头像, 强制攻击, 问题反馈, 帮派/好友/队伍扩展, and XLQY 3.0.

mod social;

use xlqy_app::{ClientCommand, TaskCommandKind};
use xlqy_core::ranking::{RankingCategory, RankingRow};
use xlqy_core::ShopItemService;

use crate::WebClient;

#[derive(Clone, Debug, Default)]
pub struct RankingState {
    pub(crate) open: bool,
    pub(crate) loading: bool,
    pub(crate) category: RankingCategory,
    pub(crate) rows: Vec<RankingRow>,
    pub(crate) error: String,
}

impl WebClient {
    pub(crate) fn on_ranking_list(&mut self, category: RankingCategory, rows: Vec<RankingRow>) {
        self.game.ranking.loading = false;
        self.game.ranking.category = category;
        self.game.ranking.rows = rows;
        self.game.ranking.error.clear();
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn on_ranking_failed(&mut self, category: Option<RankingCategory>) {
        self.game.ranking.loading = false;
        if let Some(cat) = category {
            self.game.ranking.category = cat;
        }
        self.game.ranking.error = xlqy_core::tr!("暂时无法读取排行榜，请稍后再试").to_owned();
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn ranking_open(&mut self, category_code: u8) {
        let Some(cat) = RankingCategory::from_source(category_code) else {
            return;
        };
        self.game.ranking.open = true;
        self.game.ranking.loading = true;
        self.game.ranking.category = cat;
        self.game.ranking.error.clear();
        self.send_command(&ClientCommand::RequestRanking(cat));
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn ranking_close(&mut self) {
        self.game.ranking.open = false;
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn clear_panel_request(&mut self) {
        self.game.open_panel_request = None;
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn clear_enhance_prompt(&mut self) {
        self.game.enhance_prompt = None;
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn clear_craft_prompt(&mut self) {
        self.game.craft_prompt = None;
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn resource_action(&mut self, npc_id: String, kind: u8) {
        use xlqy_app::ResourceInteraction;
        let interaction = match kind {
            0 => ResourceInteraction::Item,
            1 => ResourceInteraction::Dig,
            2 => ResourceInteraction::Gather,
            _ => return,
        };
        self.send_command(&ClientCommand::ResourceAction {
            npc_id,
            interaction,
        });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn companion_cmd(&mut self, kind: u8, target_id: String, x: u16, y: u16) {
        use xlqy_app::companions::CompanionCommand;
        let Some(map_id) = self.world().map(|w| w.char.map.clone()) else {
            return;
        };
        let cmd = match kind {
            0 => CompanionCommand::Attack { map_id, target_id },
            1 => CompanionCommand::Move { map_id, x, y },
            2 => CompanionCommand::CombatObject { map_id, target_id },
            _ => return,
        };
        self.send_command(&ClientCommand::Companion(cmd));
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn assistant_learning(&mut self, discipline: u8) {
        use xlqy_core::assistant::basic::LearningDiscipline;
        let Some(d) = LearningDiscipline::ALL.get(discipline as usize).copied() else {
            return;
        };
        self.send_command(&ClientCommand::AssistantLearning(d));
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn assistant_exchange(&mut self, kind: u8, running: bool) {
        use xlqy_core::assistant::basic::{ExchangeCommand, ExchangeKind};
        let cmd = if running {
            let Some(k) = ExchangeKind::ALL.get(kind as usize).copied() else {
                return;
            };
            ExchangeCommand::Start(k)
        } else {
            ExchangeCommand::Stop
        };
        self.send_command(&ClientCommand::AssistantExchange(cmd));
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn assistant_statistics_action(&mut self, clear: bool) {
        use xlqy_core::assistant::statistics::Action;
        let Some(state) = self.game.assistant.as_ref() else {
            return;
        };
        let authority = xlqy_app::assistant_statistics::Authority {
            synchronized: true,
            statistics_ready: state.statistics.is_some(),
            pending: false,
            run_id: state.run_id,
            runtime_revision: state.runtime_revision,
            statistics_sequence: state.statistics.as_ref().map_or(0, |s| s.sequence),
        };
        self.game.assistant_request_id = self.game.assistant_request_id.wrapping_add(1);
        let req_id = self.game.assistant_request_id;
        let action = if clear { Action::Clear } else { Action::Refresh };
        if let Some(cmd) = xlqy_app::assistant_statistics::request(action, req_id, authority) {
            self.send_command(&ClientCommand::AssistantStatistics(cmd));
            self.revision = self.revision.wrapping_add(1);
        }
    }

    pub(crate) fn sit(&mut self) {
        self.send_command(&ClientCommand::Sit);
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn set_portrait(&mut self, index: u8) {
        self.send_command(&ClientCommand::SetPortrait { index });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn forced_attack(&mut self, x: u16, y: u16) {
        self.send_command(&ClientCommand::ForcedAttack { x, y });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn open_cash_shop(&mut self) {
        self.send_command(&ClientCommand::OpenCashShopMenu);
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn shop_repair(&mut self, container: u8, slot: u16, all_items: bool) {
        let Some(shop) = self.world().and_then(|w| w.shop.as_ref()).cloned() else {
            self.game.notice(xlqy_core::tr!("请先打开可以修理的商店"));
            self.revision = self.revision.wrapping_add(1);
            return;
        };
        self.send_command(&ClientCommand::ItemService {
            service: ShopItemService::Repair,
            container,
            slot,
            all_items,
            shop_id: shop.shop_id,
            npc_id: shop.npc_id,
        });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn craft_run(&mut self, action: u8, recipe: String, quantity: u8) {
        self.send_command(&ClientCommand::Craft {
            discard_guard: 0,
            action,
            recipe,
            quantity: quantity.max(1),
        });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn craft_prompt(&mut self, action: u8) {
        self.send_command(&ClientCommand::CraftPrompt { action });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn run_item_command(&mut self, command: u8, container: u8, slot: u16, value: String) {
        self.send_command(&ClientCommand::ItemCommand {
            discard_guard: 0,
            command,
            container,
            slot,
            value,
        });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn use_bag_items(&mut self, bag_slot: u16, quantity: u16) {
        self.send_command(&ClientCommand::UseBagItems {
            bag_slot,
            quantity: quantity.max(1),
        });
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn task_command(&mut self, task_id: String, kind_code: u8) {
        let expected_revision = self
            .world()
            .and_then(|w| w.quests.iter().find(|q| q.id == task_id))
            .map_or(0, |q| q.revision);
        let kind = match kind_code {
            1 => TaskCommandKind::Hint,
            _ => TaskCommandKind::Reset,
        };
        self.send_command(&ClientCommand::TaskCommand {
            task_id,
            kind,
            expected_revision,
        });
        self.revision = self.revision.wrapping_add(1);
    }
}
