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
        &mut self,
        player: &mut PlayerState,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        param_str: &str,
        param_u64: u64,
        now_ms: u64,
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
        let Some(dest) = cfg
            .secret_realm_destination(param_str)
            .filter(|d| dungeon_page(&d.id).is_none())
        else {
            return (
                false,
                xlqy3_shared::tr!(fmt "未知秘境目的地：{param_str}"),
                None,
            );
        };
        if !dest.timed_tiers.is_empty() {
            return self.handle_timed_secret_realm(player, cfg, dest, param_u64, now_ms);
        }
        let travel = match crate::v3_rules::secret_realm_scroll_travel(player, &dest.id) {
            Ok(travel) => travel,
            Err(message) => return (false, message, None),
        };
        let [x, y] = travel.entrance;
        (
            true,
            xlqy3_shared::tr!(
                "消耗 {} 钱，传送至「{}」",
                xlqy3_shared::v3::currency::format_money_zh(travel.fee_paid),
                dest.label
            ),
            Some((
                travel.map_name,
                u16::try_from(x).unwrap_or(1776),
                u16::try_from(y).unwrap_or(770),
            )),
        )
    }

    fn handle_timed_secret_realm(
        &mut self,
        player: &mut PlayerState,
        cfg: &xlqy3_shared::v3::config::V3ConfigBundle,
        dest: &xlqy3_shared::v3::config::SecretRealmDestination,
        param_u64: u64,
        now_ms: u64,
    ) -> (bool, String, Option<(String, u16, u16)>) {
        if !crate::v3_rules::can_enter_realm(player, &dest.id) {
            return (false, xlqy3_shared::tr!("当前暂不满足进入条件").into(), None);
        }
        let old_expires = self.timed_realm_expires_at(&player.name, &dest.map_name);
        let active = old_expires > now_ms;
        let already_inside = player.map == dest.map_name;
        let (_, ex, ey) = Self::resolve_map_destination(cfg, &dest.map_name);

        // Free re-entry when ticket is still active and no purchase tier requested (`param_u64 == 0`).
        if param_u64 == 0 && active {
            let rem_secs = old_expires.saturating_sub(now_ms) / 1_000;
            let rem_zh = Self::format_timed_remaining_zh(rem_secs);
            if already_inside {
                return (
                    true,
                    xlqy3_shared::tr!("当前已在「{}」内，剩余通行时间：{}", dest.map_name, rem_zh),
                    None,
                );
            }
            return (
                true,
                xlqy3_shared::tr!(
                    "通行证有效（剩余 {}），免费重进「{}」",
                    rem_zh,
                    dest.map_name
                ),
                Some((dest.map_name.clone(), ex, ey)),
            );
        }

        // Resolve requested tier (`param_u64 == 0` with no active ticket falls back to base tier).
        let tier = if param_u64 == 0 {
            dest.timed_tiers.first()
        } else {
            u32::try_from(param_u64)
                .ok()
                .and_then(|mins| dest.timed_tiers.iter().find(|t| t.minutes == mins))
        };
        let Some(tier) = tier else {
            return (
                false,
                xlqy3_shared::tr!("无效的秘境通行时长档位，请重新选择").into(),
                None,
            );
        };

        let base_ms = old_expires.max(now_ms);
        let add_ms = u64::from(tier.minutes).saturating_mul(60_000);
        let cap_ms = if dest.max_accumulated_minutes > 0 {
            now_ms.saturating_add(u64::from(dest.max_accumulated_minutes).saturating_mul(60_000))
        } else {
            u64::MAX
        };
        if base_ms >= cap_ms {
            return (
                false,
                xlqy3_shared::tr!(
                    "「{}」累计通行时间已达上限（{}小时），暂无需续时",
                    dest.map_name,
                    dest.max_accumulated_minutes / 60
                ),
                None,
            );
        }

        if !xlqy3_shared::v3::currency::spend_money(&mut player.gold, tier.fee) {
            return (
                false,
                xlqy3_shared::tr!(
                    "钱不足：购买「{}」（{}）需要 {} 钱",
                    dest.map_name,
                    tier.label,
                    xlqy3_shared::v3::currency::format_money_zh(tier.fee)
                ),
                None,
            );
        }

        let new_expires = base_ms.saturating_add(add_ms).min(cap_ms);
        self.set_timed_realm_expires_at(&player.name, &dest.map_name, new_expires);
        let rem_secs = new_expires.saturating_sub(now_ms) / 1_000;
        let rem_zh = Self::format_timed_remaining_zh(rem_secs);
        let fee_zh = xlqy3_shared::v3::currency::format_money_zh(tier.fee);

        if already_inside {
            (
                true,
                xlqy3_shared::tr!(
                    "消耗 {} 钱，原地续时「{}」+{}（当前剩余 {}）",
                    fee_zh,
                    dest.map_name,
                    tier.label,
                    rem_zh
                ),
                None,
            )
        } else {
            (
                true,
                xlqy3_shared::tr!(
                    "消耗 {} 钱，购买「{}」{}通行证（剩余 {}）并传送入内",
                    fee_zh,
                    dest.map_name,
                    tier.label,
                    rem_zh
                ),
                Some((dest.map_name.clone(), ex, ey)),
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
