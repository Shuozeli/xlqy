//! Embedded transparent classical Xianxia RPG UI icons (generated via Codex `image_gen`)
//! and classical carved-jade hover tooltip renderer for `WindowId::Inventory`.

use bevy_egui::egui::{self, Align2, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind};
use xlqy_core::v3_ui::V3ItemCategory;
use xlqy_core::EquipSlot;
use xlqy_testkit::UiNodeKind;

use crate::screen_ui::activity_hub::fx;
use crate::screen_ui::frame::ScreenFrame;
use crate::screen_ui::glass::{self, SourceRect};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum InvIcon {
    TabEquip,
    TabItems,
    CatAll,
    CatMaterials,
    CatGems,
    CatPotions,
    CatScrolls,
    CatCosmetics,
    CatPets,
    CatQuest,
    ActStall,
    ActLockOpen,
    ActLockClosed,
    ActSort,
    ActSecretRealm,
    ActRecycle,
    ActFilter,
    ActEnchant,
    ActUpgrade,
    ActSave,
    ActSearch,
    EqWeapon,
    EqHead,
    EqBody,
    EqRobe,
    EqWrist,
    EqFoot,
    EqRing,
    EqPendant,
    EqPet,
    EqMount,
}

impl InvIcon {
    pub(super) const fn uri(self) -> &'static str {
        match self {
            Self::TabEquip => "bytes://xlqy/v3/inv-icons/tab_equip.png",
            Self::TabItems => "bytes://xlqy/v3/inv-icons/tab_items.png",
            Self::CatAll => "bytes://xlqy/v3/inv-icons/cat_all.png",
            Self::CatMaterials => "bytes://xlqy/v3/inv-icons/cat_materials.png",
            Self::CatGems => "bytes://xlqy/v3/inv-icons/cat_gems.png",
            Self::CatPotions => "bytes://xlqy/v3/inv-icons/cat_potions.png",
            Self::CatScrolls => "bytes://xlqy/v3/inv-icons/cat_scrolls.png",
            Self::CatCosmetics => "bytes://xlqy/v3/inv-icons/cat_cosmetics.png",
            Self::CatPets => "bytes://xlqy/v3/inv-icons/cat_pets.png",
            Self::CatQuest => "bytes://xlqy/v3/inv-icons/cat_quest.png",
            Self::ActStall => "bytes://xlqy/v3/inv-icons/act_stall.png",
            Self::ActLockOpen => "bytes://xlqy/v3/inv-icons/act_lock_open.png",
            Self::ActLockClosed => "bytes://xlqy/v3/inv-icons/act_lock_closed.png",
            Self::ActSort => "bytes://xlqy/v3/inv-icons/act_sort.png",
            Self::ActSecretRealm => "bytes://xlqy/v3/inv-icons/act_secret_realm.png",
            Self::ActRecycle => "bytes://xlqy/v3/inv-icons/act_recycle.png",
            Self::ActFilter => "bytes://xlqy/v3/inv-icons/act_filter.png",
            Self::ActEnchant => "bytes://xlqy/v3/inv-icons/act_enchant.png",
            Self::ActUpgrade => "bytes://xlqy/v3/inv-icons/act_upgrade.png",
            Self::ActSave => "bytes://xlqy/v3/inv-icons/act_save.png",
            Self::ActSearch => "bytes://xlqy/v3/inv-icons/act_search.png",
            Self::EqWeapon => "bytes://xlqy/v3/inv-icons/eq_weapon.png",
            Self::EqHead => "bytes://xlqy/v3/inv-icons/eq_head.png",
            Self::EqBody => "bytes://xlqy/v3/inv-icons/eq_body.png",
            Self::EqRobe => "bytes://xlqy/v3/inv-icons/eq_robe.png",
            Self::EqWrist => "bytes://xlqy/v3/inv-icons/eq_wrist.png",
            Self::EqFoot => "bytes://xlqy/v3/inv-icons/eq_foot.png",
            Self::EqRing => "bytes://xlqy/v3/inv-icons/eq_ring.png",
            Self::EqPendant => "bytes://xlqy/v3/inv-icons/eq_pendant.png",
            Self::EqPet => "bytes://xlqy/v3/inv-icons/eq_pet.png",
            Self::EqMount => "bytes://xlqy/v3/inv-icons/eq_mount.png",
        }
    }

    pub(super) const fn bytes(self) -> &'static [u8] {
        match self {
            Self::TabEquip => include_bytes!("art/icons/tab_equip.png"),
            Self::TabItems => include_bytes!("art/icons/tab_items.png"),
            Self::CatAll => include_bytes!("art/icons/cat_all.png"),
            Self::CatMaterials => include_bytes!("art/icons/cat_materials.png"),
            Self::CatGems => include_bytes!("art/icons/cat_gems.png"),
            Self::CatPotions => include_bytes!("art/icons/cat_potions.png"),
            Self::CatScrolls => include_bytes!("art/icons/cat_scrolls.png"),
            Self::CatCosmetics => include_bytes!("art/icons/cat_cosmetics.png"),
            Self::CatPets => include_bytes!("art/icons/cat_pets.png"),
            Self::CatQuest => include_bytes!("art/icons/cat_quest.png"),
            Self::ActStall => include_bytes!("art/icons/act_stall.png"),
            Self::ActLockOpen => include_bytes!("art/icons/act_lock_open.png"),
            Self::ActLockClosed => include_bytes!("art/icons/act_lock_closed.png"),
            Self::ActSort => include_bytes!("art/icons/act_sort.png"),
            Self::ActSecretRealm => include_bytes!("art/icons/act_secret_realm.png"),
            Self::ActRecycle => include_bytes!("art/icons/act_recycle.png"),
            Self::ActFilter => include_bytes!("art/icons/act_filter.png"),
            Self::ActEnchant => include_bytes!("art/icons/act_enchant.png"),
            Self::ActUpgrade => include_bytes!("art/icons/act_upgrade.png"),
            Self::ActSave => include_bytes!("art/icons/act_save.png"),
            Self::ActSearch => include_bytes!("art/icons/act_search.png"),
            Self::EqWeapon => include_bytes!("art/icons/eq_weapon.png"),
            Self::EqHead => include_bytes!("art/icons/eq_head.png"),
            Self::EqBody => include_bytes!("art/icons/eq_body.png"),
            Self::EqRobe => include_bytes!("art/icons/eq_robe.png"),
            Self::EqWrist => include_bytes!("art/icons/eq_wrist.png"),
            Self::EqFoot => include_bytes!("art/icons/eq_foot.png"),
            Self::EqRing => include_bytes!("art/icons/eq_ring.png"),
            Self::EqPendant => include_bytes!("art/icons/eq_pendant.png"),
            Self::EqPet => include_bytes!("art/icons/eq_pet.png"),
            Self::EqMount => include_bytes!("art/icons/eq_mount.png"),
        }
    }

    pub(super) const fn for_category(cat: V3ItemCategory) -> Self {
        match cat {
            V3ItemCategory::All => Self::CatAll,
            V3ItemCategory::Materials => Self::CatMaterials,
            V3ItemCategory::GemsTalismans => Self::CatGems,
            V3ItemCategory::Potions => Self::CatPotions,
            V3ItemCategory::ScrollsTokens => Self::CatScrolls,
            V3ItemCategory::CosmeticsMisc => Self::CatCosmetics,
            V3ItemCategory::PetsMounts => Self::CatPets,
            V3ItemCategory::QuestItems => Self::CatQuest,
        }
    }

    pub(super) const fn for_equip_slot(slot: EquipSlot) -> Self {
        match slot {
            EquipSlot::Weapon => Self::EqWeapon,
            EquipSlot::Head => Self::EqHead,
            EquipSlot::Body => Self::EqBody,
            EquipSlot::Robe => Self::EqRobe,
            EquipSlot::Wrist => Self::EqWrist,
            EquipSlot::Foot => Self::EqFoot,
            EquipSlot::Ring1 | EquipSlot::Ring2 => Self::EqRing,
            EquipSlot::Pet => Self::EqPet,
            EquipSlot::Mount => Self::EqMount,
        }
    }

    /// Resolve a crisp equipment icon from both name cues and canonical `slot_kind`.
    pub(super) fn for_v3_equip(slot_kind: u8, name: &str) -> Self {
        if name.contains(xlqy_core::tr!("佩")) || name.contains(xlqy_core::tr!("玉")) {
            return Self::EqPendant;
        }
        if name.contains(xlqy_core::tr!("剑"))
            || name.contains(xlqy_core::tr!("刃"))
            || name.contains(xlqy_core::tr!("刀"))
            || name.contains(xlqy_core::tr!("枪"))
            || name.contains(xlqy_core::tr!("杖"))
            || name.contains(xlqy_core::tr!("棍"))
            || name.contains(xlqy_core::tr!("扇"))
        {
            return Self::EqWeapon;
        }
        if name.contains(xlqy_core::tr!("盔"))
            || name.contains(xlqy_core::tr!("冠"))
            || name.contains(xlqy_core::tr!("帽"))
        {
            return Self::EqHead;
        }
        if name.contains(xlqy_core::tr!("袍")) || name.contains(xlqy_core::tr!("披风")) {
            return Self::EqRobe;
        }
        if name.contains(xlqy_core::tr!("甲"))
            || name.contains(xlqy_core::tr!("衣"))
            || name.contains(xlqy_core::tr!("衫"))
            || name.contains(xlqy_core::tr!("铠"))
        {
            return Self::EqBody;
        }
        if name.contains(xlqy_core::tr!("腕")) || name.contains(xlqy_core::tr!("手")) {
            return Self::EqWrist;
        }
        if name.contains(xlqy_core::tr!("靴"))
            || name.contains(xlqy_core::tr!("鞋"))
            || name.contains(xlqy_core::tr!("履"))
        {
            return Self::EqFoot;
        }
        if name.contains(xlqy_core::tr!("戒")) || name.contains(xlqy_core::tr!("环")) {
            return Self::EqRing;
        }
        match slot_kind {
            0 | 7 => Self::EqWeapon,
            1 => Self::EqHead,
            2 => Self::EqBody,
            3 => Self::EqRobe,
            4 => Self::EqWrist,
            5 => Self::EqFoot,
            6 => Self::EqRing,
            _ => Self::EqPendant,
        }
    }
}

pub(super) fn paint(ui: &egui::Ui, rect: Rect, icon: InvIcon, tint: Color32) {
    egui::Image::from_bytes(icon.uri(), icon.bytes())
        .texture_options(egui::TextureOptions::LINEAR)
        .tint(tint)
        .fit_to_exact_size(rect.size())
        .paint_at(ui, rect);
}

/// Structured floating tooltip shown whenever the user hovers an icon or V3 item/equip tile.
#[derive(Debug, Clone)]
pub(super) struct HoverCard {
    pub anchor: SourceRect,
    pub title: String,
    pub title_color: Color32,
    pub lines: Vec<(String, Color32)>,
}

impl HoverCard {
    pub(super) fn simple(anchor: SourceRect, title: impl Into<String>, detail: impl Into<String>) -> Self {
        let detail = detail.into();
        let lines = if detail.is_empty() {
            Vec::new()
        } else {
            vec![(detail, Color32::from_rgb(198, 212, 206))]
        };
        Self {
            anchor,
            title: title.into(),
            title_color: Color32::from_rgb(236, 202, 126),
            lines,
        }
    }
}

/// Paint a crisp carved-jade & burnished-gold floating hover card clamped inside the 800×600 viewport.
pub(super) fn paint_hover_card(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    card: &HoverCard,
    parent: &str,
) {
    let s = frame.plane.scale;
    let title_font = glass::font(frame, 10.2);
    let line_font = glass::font(frame, 9.0);
    let title_w_src = ui
        .painter()
        .layout_no_wrap(card.title.clone(), title_font.clone(), card.title_color)
        .rect
        .width()
        / s;
    let max_line_w_src = card
        .lines
        .iter()
        .map(|(l, col)| {
            ui.painter()
                .layout_no_wrap(l.clone(), line_font.clone(), *col)
                .rect
                .width()
                / s
        })
        .fold(title_w_src, f32::max);
    let width = (max_line_w_src + 22.0).clamp(112.0, 310.0);
    let line_h = 14.0;
    let height = 16.0
        + 16.0
        + card.lines.len() as f32 * line_h
        + if card.lines.is_empty() { 0.0 } else { 4.0 };

    // Prefer left of anchor when on right side of viewport, else right of anchor; clamp inside [6..794] x [6..590]
    let mut x = if card.anchor.0 + card.anchor.2 + 8.0 + width <= 794.0 {
        card.anchor.0 + card.anchor.2 + 8.0
    } else {
        card.anchor.0 - width - 8.0
    };
    x = x.clamp(6.0, (794.0 - width).max(6.0));
    let mut y = card.anchor.1 - 2.0;
    if y + height > 590.0 {
        y = (590.0 - height).max(6.0);
    }

    let box_src: SourceRect = (x, y, width, height);
    let rect = frame.rect(box_src.0, box_src.1, box_src.2, box_src.3);

    fx::paint_drop_shadow(ui.painter(), rect, 6.0 * s, 6.0 * s);
    ui.painter().rect_filled(
        rect,
        CornerRadius::same((5.0 * s) as u8),
        Color32::from_rgba_premultiplied(10, 18, 22, 246),
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same((5.0 * s) as u8),
        Stroke::new(1.1 * s, Color32::from_rgb(184, 146, 78)),
        StrokeKind::Inside,
    );

    let mut traces = Vec::new();
    let title_pos = Pos2::new(rect.left() + 9.0 * s, rect.top() + 8.0 * s);
    ui.painter().text(
        title_pos,
        Align2::LEFT_TOP,
        &card.title,
        title_font,
        card.title_color,
    );
    traces.push(glass::text_trace(
        &card.title,
        "inventory.hover_card.title",
        10.2,
        card.title_color,
    ));

    if !card.lines.is_empty() {
        let sep_y = rect.top() + 24.0 * s;
        ui.painter().line_segment(
            [
                Pos2::new(rect.left() + 8.0 * s, sep_y),
                Pos2::new(rect.right() - 8.0 * s, sep_y),
            ],
            Stroke::new(0.7, Color32::from_rgba_premultiplied(126, 99, 54, 150)),
        );
        for (idx, (line, col)) in card.lines.iter().enumerate() {
            let ly = rect.top() + (28.0 + idx as f32 * line_h) * s;
            ui.painter().text(
                Pos2::new(rect.left() + 9.0 * s, ly),
                Align2::LEFT_TOP,
                line,
                line_font.clone(),
                *col,
            );
            traces.push(glass::text_trace(line, "inventory.hover_card.line", 9.0, *col));
        }
    }

    frame.record(
        "inventory.hover_card",
        parent,
        UiNodeKind::Panel,
        box_src,
        traces,
        None,
    );
}
