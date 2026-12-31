use super::*;

/// The 活动大使 page where the dungeon `destination` of the 秘境卷轴 (an id or
/// a name) is entered; `None` for a place the scroll itself leads to.
pub(crate) fn dungeon_page(destination: &str) -> Option<&'static str> {
    use crate::rewards::ambassador::{CHOICE_TOWER, CHOICE_TRIALS};
    let cfg = v3_config::current();
    let id = &cfg.secret_realm_destination(destination)?.id;
    if id == crate::v3_rules::TOWER {
        return Some(CHOICE_TOWER);
    }
    xlqy3_shared::pet_mount::Trial::from_id(id).map(|_| CHOICE_TRIALS)
}

impl V3RuntimeService {
    /// Resolve a config map or dungeon alias to its concrete loaded map key and
    /// verified passable interior pixel entrance coordinates.
    pub fn resolve_map_destination(
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        map_name: &str,
    ) -> (String, u16, u16) {
        match map_name {
            other => {
                if let Some(m) = cfg.map_policy.maps.iter().find(|e| e.map_name == other) {
                    (
                        other.into(),
                        u16::try_from(m.entrance[0].max(0)).unwrap_or(1776),
                        u16::try_from(m.entrance[1].max(0)).unwrap_or(770),
                    )
                } else {
                    (other.into(), 1776, 770)
                }
            }
        }
    }

    pub(super) fn handle_secret_realm_travel(
        player: &mut PlayerState,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        param_str: &str,
    ) -> (bool, String, Option<(String, u16, u16)>) {
        if player.dead || player.life <= 0 {
            return (
                false,
                xlqy3_shared::tr!("死亡状态下无法使用秘境卷轴传送").into(),
                None,
            );
        }
        if player.on_sale {
            return (
                false,
                xlqy3_shared::tr!("摆摊状态下无法使用秘境卷轴传送，请先收摊").into(),
                None,
            );
        }
        if let Some(dest) = cfg
            .economy
            .secret_realm_scroll
            .destinations
            .iter()
            .filter(|d| dungeon_page(&d.id).is_none())
            .find(|d| d.id == param_str || d.map_name == param_str)
        {
            let gold = player.gold;
            if gold < dest.entry_fee {
                (
                    false,
                    xlqy3_shared::tr!(
                        "钱不足，进入「{}」需要 {} 钱",
                        dest.label,
                        xlqy3_shared::v3::currency::format_money_zh(dest.entry_fee)
                    ),
                    None,
                )
            } else {
                player.gold = gold - dest.entry_fee;
                let (real_map, dest_x, dest_y) =
                    Self::resolve_map_destination(cfg, &dest.map_name);
                (
                    true,
                    xlqy3_shared::tr!(
                        "消耗 {} 钱，传送至「{}」",
                        xlqy3_shared::v3::currency::format_money_zh(dest.entry_fee),
                        dest.label
                    ),
                    Some((real_map, dest_x, dest_y)),
                )
            }
        } else {
            (
                false,
                xlqy3_shared::tr!(fmt "未知秘境目的地：{param_str}"),
                None,
            )
        }
    }

    pub(super) fn handle_land_scroll_travel(
        &self,
        player: &PlayerState,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        name: &str,
        param_str: &str,
        now_ms: u64,
    ) -> (bool, String, Option<(String, u16, u16)>) {
        let target_map = param_str.trim();
        let policy = cfg.policy_for_map(target_map);
        let listed = cfg
            .map_policy
            .maps
            .iter()
            .any(|m| m.map_name == target_map && m.land_scroll_selectable);
        if player.dead || player.life <= 0 {
            return (
                false,
                xlqy3_shared::tr!("死亡状态下无法使用土地卷轴传送").into(),
                None,
            );
        }
        if player.on_sale {
            return (
                false,
                xlqy3_shared::tr!("摆摊状态下无法使用土地卷轴传送，请先收摊").into(),
                None,
            );
        }
        if !listed {
            return (
                false,
                xlqy3_shared::tr!(fmt "「{target_map}」无法直接传送，请从外层进入"),
                None,
            );
        }
        let (_, ex, ey) = Self::resolve_map_destination(cfg, target_map);
        let cp = compute_player_combat_power(player, None, self.players.get(name), now_ms);
        let status = assess_map_for_cp(cp.total_cp, &policy);
        let message = match status {
            MapDifficultyStatus::Danger => xlqy3_shared::tr!(
                "土地卷轴已送达「{}」门口 [{}, {}]！【战力警示】推荐战力 {}~{}，当前战力 {}（极度危险，受战力压制极易被秒，建议嗑丹组队或先去同阶推荐图！）",
                target_map,
                ex,
                ey,
                xlqy3_shared::v3::currency::format_money_zh(policy.recommended_cp_min),
                xlqy3_shared::v3::currency::format_money_zh(policy.recommended_cp_optimal),
                xlqy3_shared::v3::currency::format_money_zh(cp.total_cp),
            ),
            MapDifficultyStatus::Stretch => xlqy3_shared::tr!(
                "土地卷轴已送达「{}」门口 [{}, {}]！【越级高压】推荐战力 {}~{}，当前战力 {}（建议开启 24h 附魔或服用战力翻倍丹攻坚）",
                target_map,
                ex,
                ey,
                xlqy3_shared::v3::currency::format_money_zh(policy.recommended_cp_min),
                xlqy3_shared::v3::currency::format_money_zh(policy.recommended_cp_optimal),
                xlqy3_shared::v3::currency::format_money_zh(cp.total_cp),
            ),
            _ => xlqy3_shared::tr!(
                "土地卷轴已送达「{}」（{}）门口 [{}, {}]！（爆率 {:.2}x · 金词条 {:.2}x · 稀有 {:.2}x）",
                target_map,
                policy.tier_label,
                ex,
                ey,
                policy.equip_drop_mult,
                policy.gold_affix_mult,
                policy.rare_drop_mult,
            ),
        };
        (true, message, Some((target_map.to_string(), ex, ey)))
    }
}
