//! The declarative **ViewState** — a fully structured, TYPED description of
//! everything currently on screen, built purely from the interaction [`UiModel`]
//! + the authoritative server snapshot.
//!
//! This is the SINGLE source of truth for what the UI shows. Tests assert on the
//! typed fields directly (`sim.view().character.unwrap().gender == Gender::Male`);
//! the text renderer and Bevy presentation both project from it. It is a
//! client-internal Rust value — NOT a wire message (the wire is FlatBuffers), so
//! it deliberately has NO serde/JSON serialization.
//!
use super::event::{ChatChannel, FriendTab, Stat, TeamExpMode, TeamItemMode};
use super::model::{
    EquipSlot, ModalOwner, SlotRef, UiModel, WindowId, BAG_PAGE_COUNT, BAG_PAGE_SLOTS,
};
use super::world::*;

/// Player gender (原 File[Sex]) — an enum, never a bare int.
/// `head_dir()` gives the portrait folder (男主角/女主角).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Gender {
    #[default]
    Male,
    Female,
}
impl Gender {
    /// Accepts "female"/"女" as Female; everything else Male.
    pub fn from_str(s: &str) -> Gender {
        if s == "female" || s == "女" {
            Gender::Female
        } else {
            Gender::Male
        }
    }
    pub fn head_dir(self) -> &'static str {
        match self {
            Gender::Male => crate::tr!("男主角"),
            Gender::Female => crate::tr!("女主角"),
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Gender::Male => "男",
            Gender::Female => "女",
        }
    }
}

/// Skill row state (derived from SkillDef.func + learned + level).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SkillState {
    Unlearned,
    NeedPoint,
    Passive,
    Life,
    Usable,
}

/// Item category (原 ITEM_*); tooltip shows it typed, not as a raw string.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ItemKind {
    Hat,
    Adorn,
    Ring,
    Wrist,
    Cloth,
    Shoes,
    Weapon,
    Mount,
    Pet,
    Gem,
    Material,
    Food,
    PetFood,
    Charm,
    Task,
    Obj,
    #[default]
    Unknown,
}
impl ItemKind {
    pub fn parse(s: &str) -> ItemKind {
        use ItemKind::*;
        match s {
            "head" | "hat" => Hat,
            "adorn" => Adorn,
            "ring" => Ring,
            "wrist" | "glove" => Wrist,
            "cloth" | "body" => Cloth,
            "shoes" | "foot" => Shoes,
            "weapon" => Weapon,
            "mount" => Mount,
            "pet" => Pet,
            "gem" => Gem,
            "material" => Material,
            "food" => Food,
            "petfood" => PetFood,
            "charm" => Charm,
            "task" => Task,
            "obj" => Obj,
            _ => Unknown,
        }
    }
}

/// One item as shown in any slot (grid-level: enough to draw the icon + badges).
#[derive(Clone, PartialEq, Debug)]
pub struct ItemView {
    pub name: String,
    pub icon: String,
    pub qty: i64,
    pub enchant: i64, // +N badge (0 = none)
    pub item_class: i64, // 0 凡 / 1 法 / 2 宝 / 3 仙 / 4 神
    pub has_v3_enchant: bool,
    pub equip_kind: Option<u8>,
    pub equippable: bool, // click → equip
    pub usable: bool,     // click → use (else sell)
}
impl ItemView {
    pub fn from_instance(it: &ItemInstance, definitions: &[ItemDef]) -> Self {
        let definition = crate::item_catalogue::definition_by_id(definitions, &it.definition_id);
        let icon = definition
            .map(|definition| definition.visual_asset_id.clone())
            .unwrap_or_default();
        ItemView {
            name: it.name.clone(),
            icon,
            qty: it.qty,
            enchant: it.enchant,
            item_class: it.item_class,
            has_v3_enchant: it.v3_enchant_remaining_secs > 0,
            // `SnapItemDef.equip_slot` is an unsigned source-kind field, so
            // non-equipment definitions decode with zero as well.  The item
            // instance carries the authoritative classification; using the
            // definition field as a signed sentinel made consumables such as
            // 新手大礼包 look like equipment and disabled the 使用 menu row.
            equip_kind: it.equippable.then_some(it.equip_slot as u8),
            equippable: it.equippable,
            usable: it.usable,
        }
    }
}

mod item_tooltip;
mod shelf_tooltip;
mod tooltip_stats;
pub use item_tooltip::ItemTooltip;
pub use shelf_tooltip::{cash_shelf_tooltip, item_definition_tooltip};
use tooltip_stats::EffectiveTooltipStats;

/// The instance sitting at `slot` (bag/equip), by its `i`.
fn slot_instance(w: &WorldSnapshot, slot: SlotRef) -> Option<&ItemInstance> {
    let (list, idx) = match slot {
        SlotRef::Bag(i) => (&w.bag, i as i64),
        SlotRef::Equip(s) => (&w.equip, s.to_idx() as i64),
        SlotRef::Storage(i) => (&w.store, i as i64),
        SlotRef::LifeSkill(i) => (&w.craft, i as i64),
        SlotRef::Sale(i) => (&w.sale, i as i64),
        _ => return None,
    };
    list.iter().find(|it| it.i == idx)
}

/// Compose the tooltip for whatever item sits at `slot` (None if empty / no def).
pub fn item_tooltip(w: &WorldSnapshot, slot: SlotRef) -> Option<ItemTooltip> {
    let inst = slot_instance(w, slot)?;
    item_tooltip_for_instance(w, inst)
}

pub fn item_instance_tooltip(w: &WorldSnapshot, instance: &ItemInstance) -> Option<ItemTooltip> {
    item_tooltip_for_instance(w, instance)
}

mod vending;
pub use vending::{VendingBuyerView, VendingMessagesView, VendingSellerView};

/// Compose the original item hint for either side of a direct-trade slot.
/// `mine` selects the viewing player's lower grid; `false` selects the
/// partner's upper grid, matching `KmTrade::OnMouseMove`.
pub fn trade_item_tooltip(w: &WorldSnapshot, mine: bool, index: u32) -> Option<ItemTooltip> {
    let side = if mine { &w.trade.mine } else { &w.trade.theirs };
    let inst = side.items.iter().find(|item| item.i == i64::from(index))?;
    item_tooltip_for_instance(w, inst)
}

/// Compose the hint for a slot of the inspected player's gear.
/// `KmSeeItem::OnMouseMove` hit-tests the equip grid first and the carry grid
/// second (`SeeItem.cpp:76`); `equip` selects which. Requirement colours still
/// compare against the viewing character, because `DrawHintPos` always reads
/// `GpSpc` no matter whose item is under the cursor.
pub fn inspected_item_tooltip(w: &WorldSnapshot, equip: bool, index: u32) -> Option<ItemTooltip> {
    let side = if equip {
        &w.userdata.equip
    } else {
        &w.userdata.bag
    };
    let inst = side.iter().find(|item| item.i == i64::from(index))?;
    item_tooltip_for_instance(w, inst)
}

fn item_tooltip_for_instance(w: &WorldSnapshot, inst: &ItemInstance) -> Option<ItemTooltip> {
    if inst.name.is_empty() {
        return None;
    }
    let def = crate::item_catalogue::definition_by_id(&w.item_defs, &inst.definition_id);
    let ch = &w.char;
    let req = def.map(|d| &d.req);
    let rl = |sel: fn(&ItemReq) -> i64| req.map_or(0, sel);
    // KmItem shows and checks `需要等级 m_Level + m_Star * 2`. A pet's m_Level
    // follows its current level and faith above 150 lowers it (min 1).
    let kind = def.map_or(ItemKind::Unknown, |d| d.kind);
    let base_level = if kind == ItemKind::Pet {
        inst.pet_level
            .saturating_sub(inst.pet_faith.saturating_sub(150).max(0))
            .max(1)
    } else {
        rl(|r| r.level)
    };
    let req_level = base_level.saturating_add(inst.enchant.saturating_mul(2));
    let (req_gender, req_profession, req_numen, req_strength, req_celerity, req_body, req_soul) = (
        rl(|r| r.gender),
        rl(|r| r.profession),
        rl(|r| r.numen),
        rl(|r| r.strength),
        rl(|r| r.celerity),
        rl(|r| r.body),
        rl(|r| r.soul),
    );
    let player_profession = match ch.prof.as_str() {
        "释家" => 1,
        "儒家" => 2,
        "道家" => 3,
        _ => 0,
    };
    let player_gender = match ch.gender {
        Gender::Male => 1,
        Gender::Female => 2,
    };
    let req_gender_met = req_gender == 0 || req_gender == player_gender;
    let req_profession_met = req_profession == 0 || req_profession == player_profession;
    let req_level_met = ch.level >= req_level;
    let req_numen_met = ch.numen >= req_numen;
    let req_strength_met = ch.str_ >= req_strength;
    let req_celerity_met = ch.cel >= req_celerity;
    let req_body_met = ch.body >= req_body;
    let req_soul_met = ch.soul >= req_soul;
    let req_met = req_gender_met
        && req_profession_met
        && req_level_met
        && req_numen_met
        && req_strength_met
        && req_celerity_met
        && req_body_met
        && req_soul_met;
    let stats = def
        .map(|definition| EffectiveTooltipStats::from_source(inst, definition))
        .unwrap_or_default();
    let equip_slot = def.and_then(|d| {
        if d.equip_slot >= 0 {
            EquipSlot::first_for_kind(d.equip_slot as u8)
        } else {
            None
        }
    });
    Some(ItemTooltip {
        name: inst.name.clone(),
        kind,
        equip_slot,
        qty: inst.qty,
        enchant: inst.enchant,
        wear: inst.wear,
        wear_max: inst.wear_max,
        bound: inst.bound,
        quality: inst.quality,
        item_class: inst.item_class,
        unidentified: inst.unidentified,
        wu_xing: inst.wu_xing,
        appearance_flags: inst.appearance_flags,
        gem_count: inst.gem_count,
        pet_name: inst.pet_name.clone(),
        pet_level: inst.pet_level,
        pet_exp: inst.pet_exp,
        pet_life: inst.pet_life,
        pet_faith: inst.pet_faith,
        sale_price: inst.sale_price,
        // GetNetMsg sets m_SellCost: every owned item shows 卖出价格 (SHOP-03).
        sell_cost: def.and_then(|d| d.source_cost).unwrap_or(0),
        shop_price: 0,
        shop_currency: ShopCurrency::Unspecified,
        attack: stats.attack,
        defend: stats.defend,
        accuracy: stats.accuracy,
        dodge: stats.dodge,
        life: stats.life,
        thew: stats.thew,
        mana: stats.mana,
        enhance: stats.enhance,
        restore: stats.restore,
        fetch: stats.fetch,
        luck: stats.luck,
        speed: stats.speed,
        gem_max: stats.gem_max,
        req_level,
        req_base_level: base_level,
        req_gender,
        req_profession,
        req_numen,
        req_strength,
        req_celerity,
        req_body,
        req_soul,
        req_met,
        req_gender_met,
        req_profession_met,
        req_level_met,
        req_numen_met,
        req_strength_met,
        req_celerity_met,
        req_body_met,
        req_soul_met,
        use_life: def.map_or(0, |d| d.use_life),
        use_thew: def.map_or(0, |d| d.use_thew),
        use_mana: def.map_or(0, |d| d.use_mana),
        duration_seconds: def.map_or(0, |d| d.duration_seconds),
        food_restore: def.map_or_else(Default::default, |d| {
            crate::item_catalogue::scaled_restores(d, ch)
        }),
        cannot_drop: def.is_some_and(|d| d.cannot_drop),
        cannot_trade: def.is_some_and(|d| d.cannot_trade),
        cannot_player_sell: def.is_some_and(|d| d.cannot_player_sell),
        description: def.map_or_else(String::new, |d| d.description.clone()),
        inlay_stacks: inst.inlay_stacks.clone(),
        refine_lines: inst.refine_lines.clone(),
        expires_at_day: inst.expires_at_day,
        pet_spring_expires_day: inst.pet_spring_expires_day,
        pet_spring_heal: inst.pet_spring_heal,
        pet_spring_interval_secs: inst.pet_spring_interval_secs,
        pet_aptitude: inst.pet_aptitude,
        mount_tier: inst.mount_tier,
        v3_innate_affixes: inst.v3_innate_affixes.clone(),
        v3_enchant_label: inst.v3_enchant_label.clone(),
        v3_enchant_remaining_secs: inst.v3_enchant_remaining_secs,
        v3_pet_spring_remaining_secs: inst.v3_pet_spring_remaining_secs,
    })
}

/// The held-on-cursor item (source = where it was lifted from).
#[derive(Clone, PartialEq, Debug)]
pub struct CursorView {
    pub name: String,
    pub icon: String,
    pub qty: i64,
    pub source: SlotRef,
}

#[derive(Clone, PartialEq, Debug)]
pub struct SkillCursorView {
    pub skill_id: String,
    pub name: String,
}

// ───────────────────────────── character ─────────────────────────────
/// One primary attribute: server truth `value` + locally staged `pending`.
#[derive(Clone, PartialEq, Debug)]
pub struct StatView {
    pub key: Stat,     // 力/敏/体/魂 (typed)
    pub label: String, // 力/敏/体/魂 (显示)
    pub value: i64,
    pub pending: i64,
}

#[derive(Clone, PartialEq, Debug)]
pub struct CharacterView {
    pub name: String,
    pub prof: String,
    pub level: i64,
    pub title: String,
    /// 头像索引 0–50 + 性别 → \head\主角\{gender.head_dir()}\{portrait:03}m.img
    pub portrait: i64,
    pub gender: Gender,
    pub exp: i64,
    pub numen: i64,
    pub fame: i64,
    pub honor: i64,
    pub rank: i64,
    pub asc_class: AscensionClass,
    /// Source `m_Action` path: 2 picks the 魔 titles (State.cpp:217-227).
    pub asc_path: u8,
    pub married: bool,
    pub rota: String,
    pub partner: String,
    pub favor: i64,
    pub master: String,
    pub prentice: String,
    pub attack_wu_xing: u8,
    pub defend_wu_xing: u8,
    pub stats: [StatView; 4],
    /// remaining allocatable potential AFTER subtracting what's staged
    pub potential: i64,
    /// total points staged across the four stats (0 = nothing pending)
    pub staged: i64,
    /// whether 确定/取消 are shown (i.e. there is unsubmitted allocation)
    pub confirm_visible: bool,
    pub accuracy: i64,
    pub dodge: i64,
    pub life: [i64; 2],
    pub thew: [i64; 2],
    pub mana: [i64; 2],
    pub phys: [i64; 2],
    pub magic: [i64; 2],
    pub fire: [i64; 2],
    pub thunder: [i64; 2],
    pub ice: [i64; 2],
    pub poison: [i64; 2],
}

fn build_character(model: &UiModel, ch: &CharSnap) -> CharacterView {
    let al = &model.pending_alloc;
    let stat = |key: Stat, label: &str, value: i64, i: usize| StatView {
        key,
        label: label.into(),
        value,
        pending: al[i] as i64,
    };
    let staged: i64 = al.iter().map(|n| *n as i64).sum();
    CharacterView {
        name: ch.name.clone(),
        prof: ch.prof.clone(),
        level: ch.level,
        title: ch.title.clone(),
        portrait: ch.portrait,
        gender: ch.gender,
        exp: ch.exp,
        numen: ch.numen,
        fame: ch.fame,
        honor: ch.honor,
        rank: ch.rank,
        asc_class: ch.asc_class,
        asc_path: ch.asc_path,
        married: ch.married,
        rota: ch.rota.clone(),
        partner: ch.partner.clone(),
        favor: ch.favor,
        master: ch.master.clone(),
        prentice: ch.prentice.clone(),
        attack_wu_xing: ch.attack_wu_xing,
        defend_wu_xing: ch.defend_wu_xing,
        stats: [
            stat(Stat::Str, "力", ch.str_, 0),
            stat(Stat::Cel, "敏", ch.cel, 1),
            stat(Stat::Body, "体", ch.body, 2),
            stat(Stat::Soul, "魂", ch.soul, 3),
        ],
        potential: ch.base_pts - staged,
        staged,
        confirm_visible: staged > 0,
        accuracy: ch.accuracy,
        dodge: ch.dodge,
        life: ch.life,
        thew: ch.thew,
        mana: ch.mana,
        phys: ch.phys,
        magic: ch.magic,
        fire: ch.fire,
        thunder: ch.thunder,
        ice: ch.ice,
        poison: ch.poison,
    }
}

// ───────────────────────────── inventory ─────────────────────────────
#[derive(Clone, PartialEq, Debug)]
pub struct EquipCell {
    pub slot: String, // head/body/ring1/…
    pub item: Option<ItemView>,
}
#[derive(Clone, PartialEq, Debug)]
pub struct BagCell {
    pub index: i64, // GLOBAL bag index (page*40 + n)
    pub item: Option<ItemView>,
}
#[derive(Clone, PartialEq, Debug)]
pub struct InventoryView {
    pub equip: Vec<EquipCell>, // 10 cells
    pub bag_page: i64,
    pub bag_pages: i64,
    pub bag: Vec<BagCell>, // the 40 cells of the current page
    pub gold: i64,
    /// 物攻、物防、法攻、法防、命中、闪避 — the six source panel values.
    pub attributes: [i64; 6],
    pub shop_service: Option<super::ShopServiceContext>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ItemMenuRowView {
    pub index: u8,
    pub label: &'static str,
}

#[derive(Clone, PartialEq, Debug)]
pub struct ItemMenuView {
    pub slot: SlotRef,
    pub item_name: String,
    pub x: f32,
    pub y: f32,
    pub rows: Vec<ItemMenuRowView>,
}

fn build_item_menu(model: &UiModel, world: &WorldSnapshot) -> Option<ItemMenuView> {
    let menu = model.item_menu.as_ref()?;
    let occupant = super::slot_occupant(world, menu.slot)?;
    if occupant.id != menu.item.id || occupant.qty != menu.item.qty {
        return None;
    }
    let rows: Vec<ItemMenuRowView> = if matches!(menu.slot, SlotRef::Equip(_)) {
        [crate::tr!("卸下"), crate::tr!("修理")]
            .into_iter()
            .enumerate()
            .map(|(index, label)| ItemMenuRowView {
                index: index as u8,
                label,
            })
            .collect()
    } else {
        [
            crate::tr!("使用"),
            crate::tr!("装备"),
            crate::tr!("命名"),
            crate::tr!("认主"),
            crate::tr!("拆分"),
            crate::tr!("出售"),
            crate::tr!("销毁"),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, label)| ItemMenuRowView {
            index: index as u8,
            label,
        })
        .collect()
    };
    Some(ItemMenuView {
        slot: menu.slot,
        item_name: occupant.name,
        x: menu.anchor_x.clamp(0, 742) as f32,
        y: menu.anchor_y.clamp(0, 430) as f32,
        rows,
    })
}

/// The bag/equip index a held item was lifted from renders EMPTY (it's on the
/// cursor now, not yet dropped).
fn build_inventory(model: &UiModel, w: &WorldSnapshot) -> InventoryView {
    let held_bag = model.carried.as_ref().and_then(|c| match c.source {
        SlotRef::Bag(i) => Some(i as i64),
        _ => None,
    });
    let held_equip = model.carried.as_ref().and_then(|c| match c.source {
        SlotRef::Equip(s) => Some(s.to_idx() as i64),
        _ => None,
    });
    let find = |list: &[ItemInstance], idx: i64| -> Option<ItemView> {
        list.iter()
            .find(|it| it.i == idx)
            .map(|item| ItemView::from_instance(item, &w.item_defs))
    };
    let slot_names = [
        "head", "body", "ring1", "ring2", "wrist", "robe", "foot", "weapon", "mount", "pet",
    ];
    let equip = (0..10)
        .map(|i| EquipCell {
            slot: slot_names[i as usize].into(),
            item: if held_equip == Some(i) {
                None
            } else {
                find(&w.equip, i)
            },
        })
        .collect();

    // Keep the source 8×5 panel as one visual page. Product capacity extends
    // the authoritative bag to five pages while every cell retains one stable
    // global slot id for server actions and cross-page moves.
    let page = i64::from(
        model
            .win(WindowId::Inventory)
            .map_or(0, |state| state.tab)
            .min((BAG_PAGE_COUNT - 1) as u8),
    );
    let per = i64::from(BAG_PAGE_SLOTS);
    let bag = (0..per)
        .map(|n| {
            let idx = page * per + n;
            BagCell {
                index: idx,
                item: if held_bag == Some(idx) {
                    None
                } else {
                    find(&w.bag, idx)
                },
            }
        })
        .collect();
    InventoryView {
        equip,
        bag_page: page,
        bag_pages: i64::from(BAG_PAGE_COUNT),
        bag,
        gold: w.char.gold,
        attributes: [
            w.char.phys[0],
            w.char.phys[1],
            w.char.magic[0],
            w.char.magic[1],
            w.char.accuracy,
            w.char.dodge,
        ],
        shop_service: super::active_shop_service(model, w),
    }
}

// ───────────────────────────── storage / Store.cpp ─────────────────────────
#[derive(Clone, PartialEq, Debug)]
pub struct StorageCell {
    pub index: i64,
    pub item: Option<ItemView>,
}

#[derive(Clone, PartialEq, Debug)]
pub struct StorageView {
    pub slots: Vec<StorageCell>,
    pub player_gold: i64,
    pub store_gold: i64,
}

fn build_storage(model: &UiModel, w: &WorldSnapshot) -> StorageView {
    let held = model
        .carried
        .as_ref()
        .and_then(|carried| match carried.source {
            SlotRef::Storage(index) => Some(i64::from(index)),
            _ => None,
        });
    let slots = (0..64)
        .map(|index| StorageCell {
            index,
            item: if held == Some(index) {
                None
            } else {
                w.store
                    .iter()
                    .find(|item| item.i == index)
                    .map(|item| ItemView::from_instance(item, &w.item_defs))
            },
        })
        .collect();
    StorageView {
        slots,
        player_gold: w.char.gold,
        store_gold: w.store_gold,
    }
}

// ───────────────────────────── skill ─────────────────────────────
/// One skill row = the static `SkillDef` (catalogue) joined with the player's
/// learned `SkillEntry` (if any) and their current level/points. All the
/// tri-state / requirement / cost logic lives HERE (derived, not stored).
#[derive(Clone, PartialEq, Debug)]
pub struct SkillView {
    pub skill_id: String,
    pub name: String,
    pub level: i64,
    pub max_level: i64,
    pub learned: bool,
    pub state: SkillState,
    pub is_life: bool,
    pub proficiency: i64,
    pub required_proficiency: Option<i64>,
    pub cooldown: i64, // remaining cooldown ticks (0 = ready)
    /// requirement for the NEXT step (learn if unlearned, else upgrade)
    pub next_req_level: i64,
    pub next_req_numen: i64,
    /// point cost of that next step (战斗点 or 生活点 depending on is_life)
    pub next_cost: i64,
    /// whether the learn/upgrade button is enabled (all reqs + points met, not maxed)
    pub can_advance: bool,
    /// current-level cast cost (0 while unlearned)
    pub cast_mana: i64,
    pub cast_thew: i64,
    pub description: String,
    pub function: String,
    pub req_profession: String,
    pub wu_xing: String,
    pub current_level: Option<SkillLevel>,
    pub next_level: Option<SkillLevel>,
    pub player_level: i64,
    pub player_numen: i64,
    pub player_profession: String,
    pub school_points: i64,
    pub current_req_skill_met: bool,
    pub next_req_skill_met: bool,
}
/// A learned skill, flat across ALL pages — the graphical skill window draws its
/// grid from a client-side manifest layout and needs learned-state (level +
/// combat/life) for any `skill_id`, not just the current page's filtered rows.
#[derive(Clone, PartialEq, Debug)]
pub struct LearnedSkill {
    pub skill_id: String,
    pub level: i64,
    pub is_life: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct SkillPanelView {
    pub page: i64,
    pub prof: String, // 门派 — selects which schools show per tab
    pub school: u8, // 0 释家, 1 道家, 2 儒家, 3 other: picks the tab caption templates
    pub tabs: Vec<String>,
    pub fight_pts: i64,
    pub live_pts: i64,
    pub tab_points: [i64; 4], // m_TotalPoint per tab, see skill_view::tab_points
    pub skills: Vec<SkillView>, // catalogue rows for the current page (learned or not)
    pub learned: Vec<LearnedSkill>, // ALL learned skills (cross-page lookup)
}

fn build_skill_page(w: &WorldSnapshot, page: i64) -> SkillPanelView {
    // Canonical skill_id prefix must never pass through `tr!`.
    let ascii = match w.char.prof.as_str() {
        "道家" => Some("dao/"),
        "儒家" => Some("ru/"),
        "释家" => Some("shi/"),
        _ => None,
    };
    let canonical = ascii.map(|_| format!("{}/", w.char.prof));
    let ch = &w.char;
    let skills = w.skill_defs.iter().filter(|d| {
        d.page == page && (page == 3 || ascii.is_none()
            || canonical.as_deref().is_some_and(|p| d.skill_id.starts_with(p))
            || ascii.is_some_and(|p| d.skill_id.starts_with(p)))
    }).map(|d| crate::skill_view::skill_view(w, d)).collect();
    let learned = w
        .skills
        .iter()
        .map(|e| LearnedSkill {
            skill_id: e.skill_id.clone(),
            level: e.level,
            is_life: w
                .skill_defs
                .iter()
                .find(|d| d.skill_id == e.skill_id)
                .is_some_and(crate::skill_progress::is_life),
        })
        .collect();
    let (school, tabs) = match ch.prof.as_str() { // Skill.cpp:247-261 LoadSkill
        "释家" => (0, [crate::tr!("武道"), crate::tr!("禅宗"), crate::tr!("密宗"), crate::tr!("生活")]),
        "道家" => (1, [crate::tr!("咒术"), crate::tr!("符术"), crate::tr!("剑术"), crate::tr!("生活")]),
        "儒家" => (2, [crate::tr!("火系"), crate::tr!("电系"), crate::tr!("冰系"), crate::tr!("生活")]),
        _ => (3, [crate::tr!("系一"), crate::tr!("系二"), crate::tr!("系三"), crate::tr!("生活")]),
    };
    SkillPanelView {
        page, school,
        prof: ch.prof.clone(),
        tabs: tabs.map(str::to_owned).to_vec(),
        fight_pts: ch.fight_pts,
        live_pts: ch.live_pts,
        tab_points: crate::skill_view::tab_points(w),
        skills,
        learned,
    }
}

fn build_skill(model: &UiModel, w: &WorldSnapshot) -> SkillPanelView {
    build_skill_page(w, model.win(WindowId::Skill).map_or(0, |ws| ws.tab) as i64)
}

// ───────────────────────────── life skill / Combined.cpp ──────────────────
#[derive(Clone, PartialEq, Debug)]
pub struct CraftOperationView {
    pub action: u8,
    pub label: String,
    pub selected: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct CraftRequirementView {
    pub item_name: String,
    pub required: u16,
    pub owned: u32,
    pub available: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct CraftRecipeView {
    pub action: u8,
    pub recipe: String,
    pub output_item_name: String,
    pub output_quantity: u16,
    pub required_skill: String,
    pub required_skill_level: u8,
    pub learned_skill_level: u8,
    pub requirements: Vec<CraftRequirementView>,
    pub available: bool,
    pub selected: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct LifeSkillView {
    pub operations: Vec<CraftOperationView>,
    pub selected_operation: u8,
    pub recipes: Vec<CraftRecipeView>,
    pub selected_recipe: usize,
    pub scroll_starts: [usize; 3],
    pub slots: Vec<Option<ItemView>>,
    pub result: Option<CraftResult>,
    /// The latest started operation (`WorldSnapshot::craft_effect_start`).
    pub effect_start: Option<(u32, CraftResult)>,
    /// Source `GpEquip->m_Locked` (CombItem refuses every life skill).
    pub item_locked: bool,
}

fn build_life_skill(model: &UiModel, w: &WorldSnapshot) -> LifeSkillView {
    const OPERATIONS: [&str; 21] = [
        "造帽子",
        "造护腕",
        "造衣物",
        "制造鞋",
        "造武器",
        "烹饪",
        "酿酒",
        "制药",
        "炼丹",
        "合成",
        "分解",
        "精炼",
        "镶嵌",
        "认主",
        "炼化",
        "升华",
        "复活",
        "驯化",
        "修理",
        "鉴定",
        "销毁",
    ];
    let selected_operation = model.craft_operation.min(20);
    let quantity_owned = |name: &str| {
        w.bag
            .iter()
            .chain(w.craft.iter())
            .filter(|item| item.name == name)
            .map(|item| item.qty.max(0) as u32)
            .sum::<u32>()
    };
    let mut recipes = w
        .craft_recipes
        .iter()
        .filter(|recipe| recipe.action == selected_operation)
        .filter(|recipe| crate::craft_start::recipe_listed(&w.skills, recipe))
        .enumerate()
        .map(|(index, recipe)| {
            let learned_skill_level = crate::craft_start::learned_level(&w.skills, recipe);
            CraftRecipeView {
                action: recipe.action,
                recipe: recipe.recipe.clone(),
                output_item_name: recipe.output_item_name.clone(),
                output_quantity: recipe.output_quantity,
                required_skill: recipe.required_skill.clone(),
                required_skill_level: recipe.required_skill_level,
                learned_skill_level,
                requirements: recipe
                    .ingredients
                    .iter()
                    .map(|ingredient| CraftRequirementView {
                        item_name: ingredient.item_name.clone(),
                        required: ingredient.quantity,
                        owned: quantity_owned(&ingredient.item_name),
                        available: ingredient.available,
                    })
                    .collect(),
                available: recipe.available,
                selected: index == model.craft_recipe,
            }
        })
        .collect::<Vec<_>>();
    if !recipes.is_empty() && !recipes.iter().any(|recipe| recipe.selected) {
        recipes[0].selected = true;
    }
    let selected_recipe = model.craft_recipe.min(recipes.len().saturating_sub(1));
    let requirement_count = recipes
        .get(selected_recipe)
        .map_or(0, |recipe| recipe.requirements.len());
    let scroll_starts = [
        model.craft_scroll[0].min(OPERATIONS.len().saturating_sub(11)),
        model.craft_scroll[1].min(recipes.len().saturating_sub(11)),
        model.craft_scroll[2].min(requirement_count.saturating_sub(11)),
    ];
    let held_craft = model.carried.as_ref().and_then(|carried| match carried.source {
        SlotRef::LifeSkill(index) => Some(i64::from(index)),
        _ => None,
    });
    LifeSkillView {
        operations: OPERATIONS
            .iter()
            .enumerate()
            .map(|(action, label)| CraftOperationView {
                action: action as u8,
                label: crate::i18n::display_label(label),
                selected: action as u8 == selected_operation,
            })
            .collect(),
        selected_operation,
        selected_recipe,
        scroll_starts,
        recipes,
        slots: (0..32)
            .map(|slot| {
                if held_craft == Some(slot) {
                    None
                } else {
                    w.craft
                        .iter()
                        .find(|item| item.i == slot)
                        .map(|item| ItemView::from_instance(item, &w.item_defs))
                }
            })
            .collect(),
        result: w.craft_result.clone(),
        effect_start: w.craft_effect_start.clone(),
        item_locked: w.item_locked,
    }
}

// ───────────────────────────── task + query ─────────────────────────────
#[derive(Clone, PartialEq, Debug)]
pub struct QuestObjectiveView {
    pub kind: String,
    pub target: String,
    pub progress: i64,
    pub required: i64,
    pub complete: bool,
}
#[derive(Clone, PartialEq, Debug, Default)]
pub struct QuestRewardView {
    pub exp: i64,
    pub gold: i64,
    pub items: Vec<(String, i64)>,
}
#[derive(Clone, PartialEq, Debug)]
pub struct QuestView {
    pub title: String,
    pub status: String,
    pub category: String,
    /// Source `[层次]` parents above the 类型 node.
    pub hierarchy: Vec<String>,
    pub selected: bool,
}
/// The full detail panel for the selected quest (title/category/text/giver/
/// reward/objectives) — everything the task window draws below the list.
#[derive(Clone, PartialEq, Debug)]
pub struct QuestDetailView {
    pub id: String,
    pub title: String,
    pub category: String,
    /// `剩余时间：N 秒` seconds at the snapshot (TaskLog.cpp:281-300).
    pub timer_remaining_seconds: Option<i64>,
    pub text: String,
    pub description: String,
    pub reward_text: String,
    pub npc: String,
    pub reward: QuestRewardView,
    pub objectives: Vec<QuestObjectiveView>,
}
#[derive(Clone, PartialEq, Debug)]
pub struct TaskView {
    pub quests: Vec<QuestView>,
    pub selected: usize,
    pub detail: Option<QuestDetailView>,
}
fn build_task(model: &UiModel, w: &WorldSnapshot) -> TaskView {
    let normal: Vec<&Quest> = w.quests.iter().filter(|q| !q.activity).collect();
    let sel = model.win(WindowId::Task).map_or(0, |ws| ws.selected);
    let quests = normal
        .iter()
        .enumerate()
        .map(|(i, q)| QuestView {
            title: q.title.clone(),
            status: q.status.clone(),
            category: q.category.clone(),
            hierarchy: q.hierarchy.clone(),
            selected: i == sel,
        })
        .collect();
    let detail = normal.get(sel).map(|q| QuestDetailView {
        id: q.id.clone(),
        timer_remaining_seconds: q.timer_remaining_seconds,
        title: q.title.clone(),
        category: q.category.clone(),
        text: q.text.clone(),
        description: q.description.clone(),
        reward_text: q.reward_text.clone(),
        npc: q.npc.clone(),
        reward: QuestRewardView {
            exp: q.reward.exp,
            gold: q.reward.gold,
            items: q.reward.items.clone(),
        },
        objectives: q
            .objectives
            .iter()
            .map(|o| QuestObjectiveView {
                kind: o.kind.clone(),
                target: o.target.clone(),
                progress: o.progress,
                required: o.required,
                complete: o.complete,
            })
            .collect(),
    });
    TaskView {
        quests,
        selected: sel,
        detail,
    }
}

// ───────────────────────────── social 三窗 (组队/好友/交易) ─────────────────────────────
mod team;
use team::build_team;
pub use team::{team_presence, TeamMemberView, TeamNearbyView, TeamView};

mod friend;
use friend::build_friend;
pub use friend::{FriendEntry, FriendView};

/// 用户资料窗 (KmUserDataLog, 用户资料.img 446×163) — 在线好友「看好友」的 9 字段。
#[derive(Clone, PartialEq, Debug)]
pub struct UserDataView {
    pub source: UserData,
    pub equip: Vec<Option<ItemView>>,
    pub bag: Vec<Option<ItemView>>,
    pub inspection_kind: TeamInspectionKind,
    pub name: String,     // 昵称
    pub favor: i64,       // 好感
    pub level: i64,       // 等级
    pub fame: i64,        // 声望
    pub partner: String,  // 情侣
    pub prof: String,     // 职业
    pub guild: String,    // 帮派
    pub relation: String, // 关系
    pub location: String, // 位置
    pub x: i64,
    pub y: i64,
    pub portrait: i64, // 该玩家选择的头像索引
    pub gender: Gender,
}
fn build_userdata(_model: &UiModel, w: &WorldSnapshot) -> UserDataView {
    let u = &w.userdata;
    let sparse = |items: &[ItemInstance], slots: usize| {
        let mut out = vec![None; slots];
        for item in items {
            if let Some(target) = usize::try_from(item.i)
                .ok()
                .and_then(|index| out.get_mut(index))
            {
                *target = Some(ItemView::from_instance(item, &w.item_defs));
            }
        }
        out
    };
    UserDataView {
        source: u.clone(),
        equip: sparse(&u.equip, 10),
        bag: sparse(&u.bag, 40),
        inspection_kind: u.inspection_kind.clone(),
        name: u.name.clone(),
        favor: u.favor,
        level: u.level,
        fame: u.fame,
        partner: u.partner.clone(),
        prof: u.prof.clone(),
        guild: u.guild.clone(),
        relation: u.relation.clone(),
        location: u.location.clone(),
        x: u.x,
        y: u.y,
        portrait: u.portrait,
        gender: u.gender,
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct TradeSide {
    /// Exact 24 source slots. `None` preserves sparse offer-slot identity.
    pub items: Vec<Option<ItemView>>,
    pub gold: i64,
    pub locked: bool,
    pub confirmed: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct TradeView {
    pub partner: String,
    pub mine: TradeSide,
    pub theirs: TradeSide,
    pub reason: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct GuildView {
    pub revision: u64,
    pub joined: bool,
    pub name: String,
    pub master: String,
    pub level: i64,
    pub exp: i64,
    pub fame: i64,
    pub money: i64,
    pub member_count: i64,
    pub members: Vec<super::world::GuildMember>,
    /// Per-member 客户端在线 / 网页端在线, parallel to `members`; `None` when
    /// offline so the muted offline row stays unchanged.
    pub member_presence: Vec<Option<&'static str>>,
    pub notices: Vec<super::world::GuildNotice>,
    pub selected_member: usize,
    pub selected_notice: usize,
    pub pending_invitation: Option<super::world::GuildInvitation>,
    pub pending_applications: Vec<super::world::GuildApplication>,
    pub last_command_result: Option<super::world::GuildCommandResult>,
}

fn build_guild(model: &UiModel, w: &WorldSnapshot) -> GuildView {
    GuildView {
        revision: w.guild.revision,
        joined: !w.guild.name.is_empty(),
        name: w.guild.name.clone(),
        master: w.guild.master.clone(),
        level: w.guild.level,
        exp: w.guild.exp,
        fame: w.guild.fame,
        money: w.guild.money,
        member_count: w.guild.member_count.max(w.guild.members.len() as i64),
        members: w.guild.members.clone(),
        member_presence: w
            .guild
            .members
            .iter()
            .map(|member| member.online_client.indicator(member.online))
            .collect(),
        notices: w.guild.notices.clone(),
        selected_member: model.win(WindowId::Guild).map_or(0, |state| state.selected),
        selected_notice: model.guild_selected_notice,
        pending_invitation: w.guild.pending_invitation.clone(),
        pending_applications: w.guild.pending_applications.clone(),
        last_command_result: w.guild.last_command_result.clone(),
    }
}
fn build_trade(model: &UiModel, w: &WorldSnapshot) -> TradeView {
    let held_trade = model.carried.as_ref().and_then(|carried| match carried.source {
        SlotRef::Trade(index) => Some(index as usize),
        _ => None,
    });
    let side = |s: &TradeSideSnap, hide_held: bool| {
        let mut items = vec![None; 24];
        for item in &s.items {
            if let Ok(slot) = usize::try_from(item.i) {
                if hide_held && held_trade == Some(slot) {
                    continue;
                }
                if let Some(target) = items.get_mut(slot) {
                    *target = Some(ItemView::from_instance(item, &w.item_defs));
                }
            }
        }
        TradeSide {
            items,
            gold: s.gold,
            locked: s.locked,
            confirmed: s.confirmed,
        }
    };
    TradeView {
        partner: w.trade.partner.clone(),
        mine: side(&w.trade.mine, true),
        theirs: side(&w.trade.theirs, false),
        reason: w.trade.reason.clone(),
    }
}

// ───────────────────────────── nearby players (交互键) ─────────────────────────────
#[derive(Clone, PartialEq, Debug)]
pub struct NearbyPlayerView {
    pub name: String,
    pub level: i64,
    pub prof: String,
    pub selected: bool,
}
#[derive(Clone, PartialEq, Debug)]
pub struct NearbyView {
    pub players: Vec<NearbyPlayerView>,
    pub selected: usize,
    /// Original `MpcList.cpp` action order for the selected nearby player.
    pub actions: Vec<String>,
}
fn build_nearby(model: &UiModel, w: &WorldSnapshot) -> NearbyView {
    let sel = model.win(WindowId::Nearby).map_or(0, |ws| ws.selected);
    let players = super::world::nearby_players(w)
        .into_iter()
        .enumerate()
        .map(|(i, p)| NearbyPlayerView {
            name: p.name.clone(),
            level: p.level,
            prof: p.prof.clone(),
            selected: i == sel,
        })
        .collect();
    NearbyView {
        players,
        selected: sel,
        actions: vec![
            "组队".into(),
            "交易".into(),
            "好友".into(),
            crate::tr!("跟随").into(),
            crate::tr!("资料").into(),
            "私聊".into(),
            "属性".into(),
            "装备".into(),
            "帮派".into(),
            "看摊".into(),
        ],
    }
}

mod system;
use system::build_system;
pub use system::{SystemOptionView, SystemView};

// ───────────────────────────── top-level ─────────────────────────────
/// The active modal, as the view sees it (typed — tests `==` it directly).
#[derive(Clone, PartialEq, Debug)]
pub enum ModalView {
    Dialogue,
    Confirm {
        owner: ModalOwner,
        msg: String,
    },
    Input {
        owner: ModalOwner,
        prompt: String,
        draft: String,
    },
}

/// Server-owned prompts use the source client's global MessageTip surface.
/// They are deliberately independent from whether the related domain window
/// (for example the guild panel) is open.
#[derive(Clone, PartialEq, Debug)]
pub enum ServerPromptView {
    TeamInvitation { leader: String },
    TeamApplication { applicant: String },
    FriendInvitation { requester: String },
    TradeInvitation { requester_name: String },
    GuildInvitation { guild_name: String, inviter: String },
    GuildApplication { applicant: String },
}

/// The whole screen as declarative state. Sub-views are `Some` only when their
/// window is open (z-order in `windows_open`).
#[derive(Clone, PartialEq, Debug)]
pub struct ViewState {
    pub cursor: Option<CursorView>,
    pub skill_cursor: Option<SkillCursorView>,
    pub modal: Option<ModalView>,
    pub server_prompt: Option<ServerPromptView>,
    pub windows_open: Vec<WindowId>,
    pub chat_channel: ChatChannel,
    pub character: Option<CharacterView>,
    pub inventory: Option<InventoryView>,
    pub item_menu: Option<ItemMenuView>,
    pub skill: Option<SkillPanelView>,
    pub life_skill: Option<LifeSkillView>,
    pub storage: Option<StorageView>,
    pub shop: Option<super::ShopView>,
    pub vending_seller: Option<VendingSellerView>,
    pub vending_buyer: Option<VendingBuyerView>,
    pub vending_messages: Option<VendingMessagesView>,
    pub task: Option<TaskView>,
    pub task_query: Option<crate::task_query::TaskQueryView>,
    pub nearby: Option<NearbyView>,
    pub team: Option<TeamView>,
    pub friend: Option<FriendView>,
    pub trade: Option<TradeView>,
    pub guild: Option<GuildView>,
    pub user_data: Option<UserDataView>,
    pub assistant: Option<super::AssistantView>,
    pub ranking: Option<crate::ranking::RankingView>,
    pub system: Option<SystemView>,
    pub player_log: Option<crate::player_log::PlayerLogView>,
    pub activity_hub: Option<crate::activity_hub::ActivityHubView>,
    pub mailbox: Option<crate::mailbox_window::MailboxView>,
}

/// Build the full [`ViewState`] from the interaction model + server snapshot.
/// PURE — no I/O, no mutation. This is the function tests + renderers call.
pub fn build_view(model: &UiModel, w: &WorldSnapshot) -> ViewState {
    let open: Vec<WindowId> = model
        .z_order
        .iter()
        .copied()
        .filter(|id| model.is_open(*id))
        .collect();
    let is = |win: WindowId| open.contains(&win);
    ViewState {
        cursor: model.carried.as_ref().map(|c| CursorView {
            name: c.item.name.clone(),
            icon: c.item.icon.clone(),
            qty: c.item.qty as i64,
            source: c.source,
        }),
        skill_cursor: model.picked_skill.as_ref().map(|skill_id| SkillCursorView {
            name: w
                .skill_defs
                .iter()
                .find(|skill| &skill.skill_id == skill_id)
                .map_or_else(|| skill_id.clone(), |skill| skill.name.clone()),
            skill_id: skill_id.clone(),
        }),
        modal: model.modal.as_ref().map(|m| match m {
            super::model::Modal::Dialogue => ModalView::Dialogue,
            super::model::Modal::Confirm { owner, msg, .. } | super::model::Modal::Notice { owner, msg } => ModalView::Confirm {
                owner: owner.clone(),
                msg: msg.clone(),
            },
            super::model::Modal::Input { owner, prompt, .. } => ModalView::Input {
                owner: owner.clone(),
                prompt: prompt.clone(),
                draft: model.modal_draft.clone(),
            },
            super::model::Modal::TradeGoldInput { owner, prompt } => ModalView::Input {
                owner: *owner,
                prompt: prompt.clone(),
                draft: model.modal_draft.clone(),
            },
            super::model::Modal::CraftQuantityInput { owner, prompt, .. } => ModalView::Input {
                owner: *owner,
                prompt: prompt.clone(),
                draft: model.modal_draft.clone(),
            },
            super::model::Modal::StoreGoldInput { owner, prompt, .. } => ModalView::Input {
                owner: *owner,
                prompt: prompt.clone(),
                draft: model.modal_draft.clone(),
            },
            super::model::Modal::ShopQuantityInput { owner, prompt, .. } => ModalView::Input {
                owner: *owner,
                prompt: prompt.clone(),
                draft: model.modal_draft.clone(),
            },
            super::model::Modal::VendingAdvertisementInput { owner, prompt }
            | super::model::Modal::VendingPriceInput { owner, prompt, .. }
            | super::model::Modal::VendingQuantityInput { owner, prompt, .. } => ModalView::Input {
                owner: *owner,
                prompt: prompt.clone(),
                draft: model.modal_draft.clone(),
            },
        }),
        server_prompt: w
            .pending_team_invitation
            .as_ref()
            .map(|prompt| ServerPromptView::TeamInvitation {
                leader: prompt.leader.clone(),
            })
            .or_else(|| {
                w.pending_team_application.as_ref().map(|prompt| {
                    ServerPromptView::TeamApplication {
                        applicant: prompt.applicant.clone(),
                    }
                })
            })
            .or_else(|| {
                w.pending_friend_invitation.as_ref().map(|prompt| {
                    ServerPromptView::FriendInvitation {
                        requester: prompt.requester.clone(),
                    }
                })
            })
            .or_else(|| {
                w.pending_trade_invitation.as_ref().map(|prompt| {
                    ServerPromptView::TradeInvitation {
                        requester_name: prompt.requester_name.clone(),
                    }
                })
            })
            .or_else(|| {
                w.guild
                    .pending_invitation
                    .as_ref()
                    .map(|prompt| ServerPromptView::GuildInvitation {
                        guild_name: prompt.guild_name.clone(),
                        inviter: prompt.inviter.clone(),
                    })
                    .or_else(|| {
                        w.guild.pending_applications.first().map(|prompt| {
                            ServerPromptView::GuildApplication {
                                applicant: prompt.applicant.clone(),
                            }
                        })
                    })
            }),
        windows_open: open.clone(),
        chat_channel: model.chat_channel,
        character: is(WindowId::Character).then(|| build_character(model, &w.char)),
        inventory: is(WindowId::Inventory).then(|| build_inventory(model, w)),
        item_menu: build_item_menu(model, w),
        skill: is(WindowId::Skill).then(|| build_skill(model, w)),
        life_skill: is(WindowId::LifeSkill).then(|| build_life_skill(model, w)),
        storage: is(WindowId::Storage).then(|| build_storage(model, w)),
        shop: is(WindowId::Shop)
            .then(|| super::project_shop(model, w))
            .flatten(),
        vending_seller: is(WindowId::VendingSeller).then(|| VendingSellerView {
            seller_id: format!("entity/player/{}", w.char.name),
            advertisement: w.sale_ad.clone(),
            on_sale: w.on_sale,
        }),
        vending_buyer: is(WindowId::VendingBuyer)
            .then(|| {
                w.vending.as_ref().map(|vending| VendingBuyerView {
                    seller_id: vending.seller_id.clone(),
                    seller_name: vending.seller_name.clone(),
                    advertisement: vending.advertisement.clone(),
                })
            })
            .flatten(),
        vending_messages: is(WindowId::VendingMessages)
            .then(|| {
                w.vending_words.as_ref().map(|words| VendingMessagesView {
                    seller_id: words.seller_id.clone(),
                    seller_name: words.seller_name.clone(),
                    viewer_name: w.char.name.clone(),
                    words: words.words.clone(),
                    draft: model.vending_word_draft.clone(),
                    selected: model
                        .vending_word_selected
                        .min(words.words.len().saturating_sub(1)),
                    owner: words.seller_name == w.char.name,
                })
            })
            .flatten(),
        task: is(WindowId::Task).then(|| build_task(model, w)),
        task_query: is(WindowId::TaskQuery)
            .then(|| crate::task_query::project_task_query(model, w)),
        nearby: is(WindowId::Nearby).then(|| build_nearby(model, w)),
        team: is(WindowId::Team).then(|| build_team(model, w)),
        friend: is(WindowId::Friend).then(|| build_friend(model, w)),
        trade: is(WindowId::Trade).then(|| build_trade(model, w)),
        guild: is(WindowId::Guild).then(|| build_guild(model, w)),
        user_data: is(WindowId::UserData).then(|| build_userdata(model, w)),
        assistant: is(WindowId::Assistant)
            .then(|| super::project_assistant_with_world(&model.assistant, w)),
        ranking: is(WindowId::TopTen).then(|| model.ranking.view()),
        system: is(WindowId::System).then(|| build_system(model)),
        player_log: is(WindowId::PlayerLog).then(|| model.player_log.view()),
        activity_hub: is(WindowId::ActivityHub)
            .then(|| crate::activity_hub::project_hub(model, w)),
        mailbox: is(WindowId::Mailbox).then(|| crate::mailbox_window::project(model)),
    }
}
