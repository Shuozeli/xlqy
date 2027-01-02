//! `Sim` — the native, browserless twin of the console harness. It bundles a
//! [`UiModel`] + a [`FakeBackend`] (owning a typed [`WorldSnapshot`]) and drives
//! them exactly like the web client:
//!
//!   sim.dispatch("alloc:力")   ≡  window.xlqy_ui("alloc:力")
//!   sim.view()                 ≡  the structured ViewState (tests assert on this)
//!   sim.actions_sent()         ≡  the [→server] wire log
//!
//! A `dispatch` runs the SAME pipeline the app does: `parse_event → reduce →
//! (send ServerActions) → FakeBackend applies them → world updates`. No JSON.
use super::backend::FakeBackend;
use super::event::{ServerAction, UiEvent};
use super::model::{SlotRef, UiModel};
use super::text::{parse_event, render_text};
use super::view::{build_view, item_tooltip, ItemTooltip, ViewState};
use super::world::WorldSnapshot;

pub struct Sim {
    pub model: UiModel,
    pub backend: FakeBackend,
    sent: Vec<ServerAction>,
}

impl Sim {
    /// Start a sim over a typed world (the fake backend's initial state).
    pub fn new(world: WorldSnapshot) -> Self {
        Sim {
            model: UiModel::default(),
            backend: FakeBackend::new(world),
            sent: Vec::new(),
        }
    }

    /// Dispatch one console-style command. Unparseable commands return false so a
    /// typo fails loudly on the assertion, not here.
    pub fn dispatch(&mut self, cmd: &str) -> bool {
        let Some(ev) = parse_event(cmd, &self.backend.world) else {
            return false;
        };
        self.dispatch_event(ev);
        true
    }

    /// Drive an already-typed event through the same reducer/backend boundary.
    pub fn dispatch_event(&mut self, ev: UiEvent) {
        for action in crate::dispatch_with_world(&mut self.model, ev, &mut self.backend.world) {
            self.backend.apply(&action);
            self.sent.push(action);
        }
    }

    /// Dispatch a sequence; panics if any command fails to parse.
    pub fn dispatch_all(&mut self, cmds: &[&str]) {
        for c in cmds {
            assert!(self.dispatch(c), "command did not parse: {c}");
        }
    }

    /// The declarative ViewState — what tests assert on.
    pub fn view(&self) -> ViewState {
        build_view(&self.model, &self.backend.world)
    }
    /// The hover tooltip for the item at `slot` (ItemDef ⋈ ItemSlot instance).
    pub fn tooltip(&self, slot: SlotRef) -> Option<ItemTooltip> {
        item_tooltip(&self.backend.world, slot)
    }
    /// Human-readable debug render (NOT a test judge — for eyeballing failures).
    pub fn text(&self) -> String {
        render_text(&self.model, &self.backend.world)
    }

    /// Every ServerAction sent so far (the wire log).
    pub fn actions_sent(&self) -> &[ServerAction] {
        &self.sent
    }
    /// Verbs sent so far, in order (ergonomic for assertions).
    pub fn verbs_sent(&self) -> Vec<&str> {
        self.sent
            .iter()
            .map(|action| match action {
                ServerAction::Act { verb, .. } => verb.as_str(),
                ServerAction::Trade(intent) => intent.verb(),
                ServerAction::Chat { .. } => "chat",
                ServerAction::Discard { .. } => "discard",
                ServerAction::Craft { .. } => "craft",
                ServerAction::CraftPrompt { .. } => "craft-prompt",
                ServerAction::MoveItem { .. } => "move-item",
                ServerAction::StoreBatch { .. } => "store-batch",
                ServerAction::TransferStoreGold { .. } => "transfer-store-gold",
                ServerAction::OpenCashShopMenu => "open-cash-shop-menu",
                ServerAction::OpenAssistantShop(_) => "open-assistant-shop",
                ServerAction::RequestRanking(_) => "request-ranking",
                ServerAction::RequestPlayerLog(_) => "request-player-log",
                ServerAction::Afk(_) => "afk",
                ServerAction::SetLocale(_) => "set-locale",
                ServerAction::OpenGuide(_) => "open-guide",
                ServerAction::Welfare(_) => "welfare",
                ServerAction::Mailbox(_) => "mailbox",
                ServerAction::Feedback(_) => "feedback",
                ServerAction::V3(_) => "v3",
                ServerAction::EquipmentUpgrade(_) => "equipment-upgrade",
                ServerAction::EquipmentRefine(_) => "equipment-refine",
                ServerAction::EquipmentInlay(_) => "equipment-inlay",
                ServerAction::EquipmentRecycle(_) => "equipment-recycle",
                ServerAction::AssistantWindow(_) => "assistant-window",
                ServerAction::AssistantStatistics(_) => "assistant-statistics",
                ServerAction::AssistantMedicine(_) => "assistant-medicine-edit",
                ServerAction::AssistantProtection(_) => "assistant-protection-edit",
                ServerAction::AssistantChat(_) => "assistant-chat-edit",
                ServerAction::AssistantBasic(_) => "assistant-basic-edit",
                ServerAction::AssistantLearning(_) => "assistant-learning",
                ServerAction::AssistantExchange(_) => "assistant-exchange",
                ServerAction::AssistantFilters(_) => "assistant-filters-edit",
                ServerAction::AssistantSkill(_) => "assistant-skill-edit",
                ServerAction::AssistantActivityEnabled { .. } => "assistant-activity-edit",
                ServerAction::BuyItem { .. } => "buy-item",
                ServerAction::SellItem { .. } => "sell-item",
                ServerAction::InventoryItem { .. } => "inventory-item",
                ServerAction::ItemService { .. } => "item-service",
                ServerAction::Vending { .. } => "vending",
                ServerAction::BuyVendingItem { .. } => "buy-vending-item",
                ServerAction::NavigateTaskNpc { .. } => "navigate-task-npc",
                ServerAction::NavigateNpc { .. } => "navigate-npc",
                ServerAction::GoTo(_) => "go-to",
                ServerAction::ToggleMount => "toggle-mount",
                ServerAction::Sit => "sit",
                ServerAction::AppearanceAction(_) => "appearance-action",
                ServerAction::SetPkMode(_) => "set-pk-mode",
                ServerAction::Quit => "quit",
                ServerAction::ReturnToLogin => "return-to-login",
            })
            .collect()
    }
    /// Forget the wire log (to assert only about actions after this point).
    pub fn clear_sent(&mut self) {
        self.sent.clear();
    }
}
