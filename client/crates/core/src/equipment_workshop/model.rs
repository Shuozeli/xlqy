use crate::activity_hub::ActivityTab;
use crate::model::SlotRef;

/// The five tabs of the unified 欧冶子「神兵工坊」window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkshopTab {
    #[default]
    Enhance,
    Upgrade,
    Forge,
    Refine,
    Inlay,
}

impl WorkshopTab {
    pub const ALL: [Self; 5] = [
        Self::Enhance,
        Self::Upgrade,
        Self::Forge,
        Self::Refine,
        Self::Inlay,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Enhance => "enhance",
            Self::Upgrade => "upgrade",
            Self::Forge => "forge",
            Self::Refine => "refine",
            Self::Inlay => "inlay",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Enhance => crate::tr!("强化"),
            Self::Upgrade => crate::tr!("升级"),
            Self::Forge => crate::tr!("锻造神器"),
            Self::Refine => crate::tr!("洗练"),
            Self::Inlay => crate::tr!("镶嵌"),
        }
    }
}

/// Which item list the left-hand selector currently displays.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WorkshopSource {
    #[default]
    Equipped,
    Bag,
}

/// Actionable material-source destination shown beside missing materials.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MaterialSource {
    pub hint: &'static str,
    pub tab: ActivityTab,
}

impl MaterialSource {
    pub fn enhance_gem() -> Self {
        Self {
            hint: crate::tr!("来源：每日任务 · 签到 · 通天塔 · 声望兑换"),
            tab: ActivityTab::Daily,
        }
    }

    pub fn refine_stone() -> Self {
        Self {
            hint: crate::tr!("来源：活跃60/100宝箱 · 通天塔 · 累签 · 回收"),
            tab: ActivityTab::Dungeon,
        }
    }

    pub fn inlay_gem() -> Self {
        Self {
            hint: crate::tr!("来源：每日签到 · 每日任务 · 活跃/周常宝箱"),
            tab: ActivityTab::Daily,
        }
    }

    pub fn for_material(name: &str) -> Self {
        if name.contains("强化宝石")
            || name.contains("强化幸运符")
            || name.contains("强化保护")
            || name.contains("Enhance")
        {
            Self::enhance_gem()
        } else if name.contains("洗练石") || name.contains("Refine") {
            Self::refine_stone()
        } else if name.contains("神器碎片") || name.contains("Artifact") {
            Self {
                hint: crate::tr!("来源：活跃100宝箱 · 通天塔10/20/30层 · 赛季 · 回收"),
                tab: ActivityTab::Dungeon,
            }
        } else if name.contains("灵羽") || name.contains("Feather") {
            Self {
                hint: crate::tr!("来源：御风台试炼（S级×4）"),
                tab: ActivityTab::Dungeon,
            }
        } else if name.contains("升级宝石") || name.contains("Upgrade") {
            Self {
                hint: crate::tr!("来源：通天塔10/20/30层 · 御风台 · 赛季10级"),
                tab: ActivityTab::Dungeon,
            }
        } else {
            Self::inlay_gem()
        }
    }
}

/// 说明: how the workshop's steps fit together.
pub fn help_tips() -> [&'static str; 6] {
    [
        crate::tr!("推荐成长顺序：1.先强化到5~7★ → 2.逐步升级至70/80/90级 → 3.凑10碎片锻造神器 → 4.洗练与叠宝石。"),
        crate::tr!("100% 继承不浪费：装备升级与锻造神器均完整保留强化星级、品质、洗练词条与全部宝石层数。"),
        crate::tr!("直接点选已穿戴装备即可操作，切换装备或关闭工坊会自动穿回原位（若升级后等级不足则自动退回背包）。"),
        crate::tr!("锻造策略：60级及以下仙器锻造神器仅需「神器碎片×10」；70级及以上需「70级神器碎片×10」。"),
        crate::tr!("每日必成：每天第一次强化低星装备必定成功，低星失败也不掉星。强化保底：失败累积点数，满 200 下次必成。背包里的幸运符/保护/灵符自动生效。"),
        crate::tr!("材料主要来源：通天塔（洗练石/升级宝石/碎片）、御风台（坐骑灵羽/升级宝石）、活跃100宝箱与每日签到。"),
    ]
}

/// Typed UI events emitted by the unified 欧冶子「神兵工坊」window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EquipmentWorkshopUiEvent {
    SelectTab(WorkshopTab),
    SelectSource(WorkshopSource),
    SelectItem(SlotRef),
    EnhanceOnce,
    ToggleOnlyOwnedGems,
    ToggleHelp,
    ClearCraftToBag,
    JumpMaterialSource(ActivityTab),
    Close,
}

/// Connection-local state for the unified 欧冶子「神兵工坊」window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EquipmentWorkshopState {
    pub active_tab: WorkshopTab,
    pub source: WorkshopSource,
    /// Where the item currently staged in `LifeSkill(0)` originated, so
    /// switching items or closing restores it cleanly back to worn/bag.
    pub staged_origin: Option<SlotRef>,
    /// Worn gear among several box items (`crate::craft_box`).
    pub worn_in_box: Vec<crate::craft_box::WornOrigin>,
    /// Set once when the workshop first opens with an empty craft box so the
    /// first equipped/bag item is auto-staged without manual dragging.
    pub pending_auto_select: bool,
    pub only_owned_gems: bool,
    pub show_help: bool,
    /// Pending auto-handshake step counter when clicking 欧冶子 so the legacy
    /// multi-step dialogue opens the 5-in-1 workshop in a single click.
    pub ouyezi_shortcut_steps: u8,
    /// Last server-reported enhancement pity progress (`0..=200`).
    pub enhance_pity: Option<u16>,
    /// Last enhance result banner `(succeeded, text)`.
    pub last_enhance_notice: Option<(bool, String)>,
}

impl EquipmentWorkshopState {
    /// Called when the server opens the 欧冶子 window (`EquipmentUpgradePreview`).
    pub fn on_opened(&mut self, craft_empty: bool) {
        self.ouyezi_shortcut_steps = 0;
        self.show_help = false;
        self.last_enhance_notice = None;
        self.pending_auto_select = craft_empty && self.staged_origin.is_none();
    }

    /// Extract `强化保底：x/200` (or EN `Enhancement Pity: x/200`) from a system line.
    pub fn observe_system_line(&mut self, text: &str) {
        if text.contains("强化成功")
            || text.contains("强化保底生效")
            || text.contains("enhancement succeeded")
            || text.contains("Enhancement pity active")
        {
            self.enhance_pity = Some(0);
            return;
        }
        let rest = text
            .split("强化保底：")
            .nth(1)
            .or_else(|| text.split("Enhancement Pity:").nth(1));
        if let Some(rest) = rest {
            if let Some(num) = rest.split('/').next() {
                if let Ok(points) = num.trim().parse::<u16>() {
                    self.enhance_pity = Some(points.min(200));
                }
            }
        }
    }

    /// Record the latest enhance result for the workshop banner.
    pub fn observe_craft_result(&mut self, result: &crate::world::CraftResult) {
        if result.phase != crate::world::CraftPhase::Completed {
            return;
        }
        let is_enhance = result.action == crate::craft_start::ENHANCE_ACTION
            || result.action == crate::auto_enhance::SCRIPT_RESULT_ACTION;
        if !is_enhance {
            return;
        }
        let text = if result.ok {
            crate::tr!("强化成功！").to_string()
        } else if result.reason == "enhancement-failed" {
            crate::tr!("强化失败，已累积保底进度").to_string()
        } else if !result.reason.is_empty() && result.reason != "enhancement-not-started" {
            result.reason.clone()
        } else {
            crate::tr!("强化未执行，请检查材料或装备条件").to_string()
        };
        self.last_enhance_notice = Some((result.ok, text));
    }

    /// Reset transient session state while keeping learned `enhance_pity`.
    pub fn close(&mut self) {
        self.staged_origin = None;
        self.pending_auto_select = false;
        self.show_help = false;
        self.last_enhance_notice = None;
    }
}
