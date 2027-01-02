//! Authoritative XLQY 3.0 Player Wardrobe (外观衣橱) & Pet Transmog (宠物外观幻化).
//!
//! Pure in-game `钱` billing:
//! - Standard options use pay-per-change (`ApplyCosmetic`).
//! - Resetting to default (`0` / `""` / `reset_all`) is always free.
//! - Gold-only exclusive cosmetics (`UnlockCosmetic`) are permanently recorded
//!   in `owned_exclusives` and free to re-apply once owned.

use xlqy3_shared::models::PlayerState;
use xlqy3_shared::v3::config::V3ConfigBundle;
use xlqy3_shared::v3::currency::format_money_zh;
use xlqy3_shared::v3::wardrobe::{
    aura_tint_name, parse_cosmetic_apply, CosmeticApplyRequest, V3WardrobeExclusiveWire,
    V3WardrobeStateWire, COSMETIC_HIDE, MAX_CLOTH_ID, MAX_EFFECT_CLASS, MAX_STANDARD_AURA_TINT,
    MAX_WEAPON_ID,
};

use super::*;
use crate::pets::PetCatalogue;

/// Apply active wardrobe overrides onto `player`'s projected equipment
/// appearance (`cloth_appearance`, `weapon_appearance`, `cloth_class`,
/// `weapon_class`), preserving strict priority for scripted transforms
/// (`high byte 1..=6`) and wedding outfits (`high byte 8`).
pub(crate) fn apply_equipment_cosmetics(player: &mut PlayerState) {
    let body = player.cloth_appearance >> 8;
    if (1..=6).contains(&body) || body == 8 {
        return;
    }
    let c = &player.cosmetics;
    if (1..=MAX_CLOTH_ID).contains(&c.cloth_override) {
        player.cloth_appearance = u16::from(c.cloth_override);
    }
    if c.weapon_override == COSMETIC_HIDE {
        player.weapon_appearance = 0;
    } else if (1..=MAX_WEAPON_ID).contains(&c.weapon_override) {
        player.weapon_appearance = u16::from(c.weapon_override);
    }

    if c.cloth_class_override == COSMETIC_HIDE {
        player.cloth_class = 0;
    } else if (1..=MAX_EFFECT_CLASS).contains(&c.cloth_class_override) {
        player.cloth_class = c.cloth_class_override;
    }

    if player.weapon_appearance & 0xff == 0 || c.weapon_class_override == COSMETIC_HIDE {
        player.weapon_class = 0;
    } else if (1..=MAX_EFFECT_CLASS).contains(&c.weapon_class_override) {
        player.weapon_class = c.weapon_class_override;
    }
}

fn class_label(class: u8) -> &'static str {
    match class {
        1 => xlqy3_shared::tr!("法器光效"),
        2 => xlqy3_shared::tr!("宝器光效"),
        3 => xlqy3_shared::tr!("仙器光效"),
        4 => xlqy3_shared::tr!("神器光效"),
        COSMETIC_HIDE => xlqy3_shared::tr!("隐藏光效"),
        _ => xlqy3_shared::tr!("跟随装备"),
    }
}

impl V3RuntimeService {
    /// Mirror `V3PlayerRecord.wardrobe` onto `player.cosmetics`.
    pub fn sync_player_wardrobe(&mut self, player: &mut PlayerState) {
        self.ensure_player_record(player);
        if let Some(rec) = self.players.get(&player.name) {
            player.cosmetics = rec.wardrobe.to_active_cosmetics();
        }
    }

    /// Hydrate both titles and wardrobe cosmetics on login, then re-project
    /// equipment and mount appearances so the very first snapshot & observer
    /// broadcast carry saved cosmetics.
    pub fn sync_player_login_state(
        &mut self,
        player: &mut PlayerState,
        data: &crate::world::GameData,
        now_ms: u64,
    ) {
        self.sync_player_titles(player, now_ms);
        self.sync_player_wardrobe(player);
        crate::equipment::project_source_equipment_appearance(player, &data.items);
        data.mounts.synchronize_player(player);
    }

    pub(crate) fn build_wardrobe_wire(
        &self,
        rec: &crate::v3_store::V3PlayerRecord,
        cfg: &V3ConfigBundle,
    ) -> V3WardrobeStateWire {
        let w = &rec.wardrobe;
        let p = &cfg.wardrobe.prices;
        let exclusives = cfg
            .wardrobe
            .exclusives
            .iter()
            .map(|e| V3WardrobeExclusiveWire {
                id: e.id.clone(),
                name: e.name.clone(),
                description: e.description.clone(),
                price_money: e.price_money,
                aura_tint_id: e.aura_tint_id,
                cloth_aura_class: e.cloth_aura_class,
                owned: w.owned_exclusives.contains(&e.id),
            })
            .collect();
        V3WardrobeStateWire {
            cloth_override: w.cloth_override,
            weapon_override: w.weapon_override,
            mount_override: w.mount_override,
            cloth_class_override: w.cloth_class_override,
            weapon_class_override: w.weapon_class_override,
            aura_tint: w.aura_tint,
            pet_skin_override: w.pet_skin_override.clone(),
            owned_exclusives: w.owned_exclusives.iter().cloned().collect(),
            cloth_price: p.cloth_apply,
            weapon_price: p.weapon_apply,
            mount_price: p.mount_apply,
            cloth_aura_price: p.cloth_aura_apply,
            weapon_glow_price: p.weapon_glow_apply,
            aura_tint_price: p.aura_tint_apply,
            pet_standard_price: p.pet_standard_apply,
            pet_mythic_price: p.pet_mythic_apply,
            exclusives,
        }
    }

    /// Permanently unlock a high-price pure-gold exclusive cosmetic and apply it.
    pub(crate) fn handle_unlock_cosmetic(
        &mut self,
        player: &mut PlayerState,
        cfg: &V3ConfigBundle,
        name: &str,
        param_str: &str,
    ) -> (bool, String) {
        let id = param_str.trim();
        let Some(def) = cfg.wardrobe.exclusive_by_id(id) else {
            return (false, xlqy3_shared::tr!("未找到该典藏限定外观").into());
        };
        let Some(rec) = self.players.get_mut(name) else {
            return (false, xlqy3_shared::tr!("角色数据未就绪").into());
        };
        if rec.wardrobe.owned_exclusives.contains(&def.id) {
            return (
                true,
                xlqy3_shared::tr!("已永久收藏「{}」，可直接免费切换穿戴", def.name),
            );
        }
        if player.gold < def.price_money {
            return (
                false,
                xlqy3_shared::tr!(
                    "钱不足：收藏「{}」需要 {} 钱",
                    def.name,
                    format_money_zh(def.price_money)
                ),
            );
        }
        player.gold = player.gold.saturating_sub(def.price_money);
        rec.wardrobe.owned_exclusives.insert(def.id.clone());
        if def.aura_tint_id > 0 {
            rec.wardrobe.aura_tint = def.aura_tint_id;
        }
        if (1..=MAX_EFFECT_CLASS).contains(&def.cloth_aura_class) {
            rec.wardrobe.cloth_class_override = def.cloth_aura_class;
        }
        player.cosmetics = rec.wardrobe.to_active_cosmetics();
        self.unsaved.record(rec);
        (
            true,
            xlqy3_shared::tr!(
                "已消耗 {} 钱永久收藏并穿戴典藏限定「{}」（后续切换免费）",
                format_money_zh(def.price_money),
                def.name
            ),
        )
    }

    /// Apply a pay-per-change wardrobe override, free reset, or owned exclusive.
    pub(crate) fn handle_apply_cosmetic(
        &mut self,
        player: &mut PlayerState,
        pets: &PetCatalogue,
        cfg: &V3ConfigBundle,
        name: &str,
        param_str: &str,
    ) -> (bool, String) {
        let req = match parse_cosmetic_apply(param_str) {
            Ok(req) => req,
            Err(err) => return (false, err),
        };
        let Some(rec) = self.players.get_mut(name) else {
            return (false, xlqy3_shared::tr!("角色数据未就绪").into());
        };
        let prices = &cfg.wardrobe.prices;
        let w = &mut rec.wardrobe;

        // 1. Check no-op first (0 钱, friendly message).
        let already_active = match &req {
            CosmeticApplyRequest::Cloth(v) => w.cloth_override == *v,
            CosmeticApplyRequest::Weapon(v) => w.weapon_override == *v,
            CosmeticApplyRequest::Mount(v) => w.mount_override == *v,
            CosmeticApplyRequest::ClothAura(v) => w.cloth_class_override == *v,
            CosmeticApplyRequest::WeaponGlow(v) => w.weapon_class_override == *v,
            CosmeticApplyRequest::AuraTint(v) => w.aura_tint == *v,
            CosmeticApplyRequest::PetSkin(s) => w.pet_skin_override == *s,
            CosmeticApplyRequest::Exclusive(id) => cfg
                .wardrobe
                .exclusive_by_id(id)
                .is_some_and(|e| {
                    w.aura_tint == e.aura_tint_id
                        && (e.cloth_aura_class == 0
                            || w.cloth_class_override == e.cloth_aura_class)
                }),
            CosmeticApplyRequest::ResetAll => {
                w.cloth_override == 0
                    && w.weapon_override == 0
                    && w.mount_override == 0
                    && w.cloth_class_override == 0
                    && w.weapon_class_override == 0
                    && w.aura_tint == 0
                    && w.pet_skin_override.is_empty()
            }
        };
        if already_active {
            return (
                true,
                xlqy3_shared::tr!("当前已穿戴该外观，未扣除任何费用").into(),
            );
        }

        // 2. Validate target & determine pure-gold cost.
        let (cost, desc): (u64, String) = match &req {
            CosmeticApplyRequest::Cloth(0) => (0, xlqy3_shared::tr!("衣服外观已恢复跟随装备").into()),
            CosmeticApplyRequest::Cloth(n) => (
                prices.cloth_apply,
                xlqy3_shared::tr!("衣服外观已幻化为 {} 阶时装", n),
            ),
            CosmeticApplyRequest::Weapon(0) => (0, xlqy3_shared::tr!("武器外观已恢复跟随装备").into()),
            CosmeticApplyRequest::Weapon(COSMETIC_HIDE) => (
                prices.weapon_apply,
                xlqy3_shared::tr!("武器外观已设为隐藏").into(),
            ),
            CosmeticApplyRequest::Weapon(n) => (
                prices.weapon_apply,
                xlqy3_shared::tr!("武器外观已幻化为 {} 阶神兵", n),
            ),
            CosmeticApplyRequest::Mount(0) => (0, xlqy3_shared::tr!("坐骑外观已恢复跟随坐骑").into()),
            CosmeticApplyRequest::Mount(n) => (
                prices.mount_apply,
                xlqy3_shared::tr!("坐骑外观已幻化为 {} 号坐骑（真实速度与属性不变）", n),
            ),
            CosmeticApplyRequest::ClothAura(0) => {
                (0, xlqy3_shared::tr!("衣服光环已恢复跟随装备").into())
            }
            CosmeticApplyRequest::ClothAura(v) => (
                prices.cloth_aura_apply,
                xlqy3_shared::tr!("衣服光环已设为：{}", class_label(*v)),
            ),
            CosmeticApplyRequest::WeaponGlow(0) => {
                (0, xlqy3_shared::tr!("武器流光已恢复跟随装备").into())
            }
            CosmeticApplyRequest::WeaponGlow(v) => (
                prices.weapon_glow_apply,
                xlqy3_shared::tr!("武器流光已设为：{}", class_label(*v)),
            ),
            CosmeticApplyRequest::AuraTint(0) => {
                (0, xlqy3_shared::tr!("光环染色已恢复原色").into())
            }
            CosmeticApplyRequest::AuraTint(t) if *t <= MAX_STANDARD_AURA_TINT => (
                prices.aura_tint_apply,
                xlqy3_shared::tr!("光环已染色为「{}」", aura_tint_name(*t)),
            ),
            CosmeticApplyRequest::AuraTint(t) => {
                let Some(excl) = cfg.wardrobe.exclusive_by_aura_tint(*t) else {
                    return (false, xlqy3_shared::tr!("无效的光环染色编号").into());
                };
                if !w.owned_exclusives.contains(&excl.id) {
                    return (
                        false,
                        xlqy3_shared::tr!(
                            "「{}」为典藏限定，请先以 {} 钱永久收藏",
                            excl.name,
                            format_money_zh(excl.price_money)
                        ),
                    );
                }
                (
                    0,
                    xlqy3_shared::tr!("已免费切换至典藏光环染色「{}」", excl.name),
                )
            }
            CosmeticApplyRequest::Exclusive(id) => {
                let Some(excl) = cfg.wardrobe.exclusive_by_id(id) else {
                    return (false, xlqy3_shared::tr!("未找到该典藏限定外观").into());
                };
                if !w.owned_exclusives.contains(&excl.id) {
                    return (
                        false,
                        xlqy3_shared::tr!(
                            "尚未收藏「{}」，请先以 {} 钱永久收藏",
                            excl.name,
                            format_money_zh(excl.price_money)
                        ),
                    );
                }
                (
                    0,
                    xlqy3_shared::tr!("已免费穿戴典藏限定「{}」", excl.name),
                )
            }
            CosmeticApplyRequest::PetSkin(pet_name) if pet_name.is_empty() => {
                (0, xlqy3_shared::tr!("宠物外观已恢复原貌").into())
            }
            CosmeticApplyRequest::PetSkin(pet_name) => {
                if pets.runtime_visual_by_name(pet_name).is_none() {
                    return (
                        false,
                        xlqy3_shared::tr!("图鉴中未找到宠物「{}」的有效外观", pet_name),
                    );
                }
                let is_mythic = cfg
                    .pets_gacha
                    .gacha
                    .mythic_pool
                    .iter()
                    .any(|m| m == pet_name);
                let fee = if is_mythic {
                    prices.pet_mythic_apply
                } else {
                    prices.pet_standard_apply
                };
                (
                    fee,
                    xlqy3_shared::tr!(
                        "出战宠物外观已幻化为「{}」（100%保留真实属性、星级与神兽被动）",
                        pet_name
                    ),
                )
            }
            CosmeticApplyRequest::ResetAll => {
                (0, xlqy3_shared::tr!("已全部恢复默认外观（免费）").into())
            }
        };

        if cost > 0 {
            if player.gold < cost {
                return (
                    false,
                    xlqy3_shared::tr!("钱不足：本次外观幻化需要 {} 钱", format_money_zh(cost)),
                );
            }
            player.gold = player.gold.saturating_sub(cost);
        }

        // 3. Commit override.
        match req {
            CosmeticApplyRequest::Cloth(v) => w.cloth_override = v,
            CosmeticApplyRequest::Weapon(v) => w.weapon_override = v,
            CosmeticApplyRequest::Mount(v) => w.mount_override = v,
            CosmeticApplyRequest::ClothAura(v) => w.cloth_class_override = v,
            CosmeticApplyRequest::WeaponGlow(v) => w.weapon_class_override = v,
            CosmeticApplyRequest::AuraTint(v) => w.aura_tint = v,
            CosmeticApplyRequest::PetSkin(s) => w.pet_skin_override = s,
            CosmeticApplyRequest::Exclusive(id) => {
                if let Some(excl) = cfg.wardrobe.exclusive_by_id(&id) {
                    if excl.aura_tint_id > 0 {
                        w.aura_tint = excl.aura_tint_id;
                    }
                    if (1..=MAX_EFFECT_CLASS).contains(&excl.cloth_aura_class) {
                        w.cloth_class_override = excl.cloth_aura_class;
                    }
                }
            }
            CosmeticApplyRequest::ResetAll => {
                w.cloth_override = 0;
                w.weapon_override = 0;
                w.mount_override = 0;
                w.cloth_class_override = 0;
                w.weapon_class_override = 0;
                w.aura_tint = 0;
                w.pet_skin_override.clear();
            }
        }
        player.cosmetics = w.to_active_cosmetics();
        self.unsaved.record(rec);

        let message = if cost > 0 {
            xlqy3_shared::tr!("{}（消耗 {} 钱）", desc, format_money_zh(cost))
        } else {
            desc
        };
        (true, message)
    }
}
