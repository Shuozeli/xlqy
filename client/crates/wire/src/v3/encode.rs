//! A 3.0 action as the server reads it.

use super::*;

/// Encode a size-prefixed `C2sWrapper { C2sV3Action }` binary FlatBuffers frame.
pub fn encode_v3_action(action: &V3ActionRequest) -> Vec<u8> {
    let mut b = flatbuffers::FlatBufferBuilder::with_capacity(128);
    let mut filter_rule: Option<&UiEquipFilterRule> = None;
    let (kind, param_str, param_u64, min_tier, min_affixes, min_gold_affixes) = match action {
        V3ActionRequest::Status => (p::V3ActionKind::Status, "", 0, 0, 0, 0),
        V3ActionRequest::SecretRealmTravel(id) => {
            (p::V3ActionKind::SecretRealmTravel, id.as_str(), 0, 0, 0, 0)
        }
        V3ActionRequest::GachaPull => (p::V3ActionKind::GachaPull, "", 0, 0, 0, 0),
        V3ActionRequest::GachaPull10 => (p::V3ActionKind::GachaPull10, "", 0, 0, 0, 0),
        V3ActionRequest::OneClickRecycle => (p::V3ActionKind::OneClickRecycle, "", 0, 0, 0, 0),
        V3ActionRequest::RecycleSingleEquip(uid) => {
            (p::V3ActionKind::OneClickRecycle, "", *uid, 0, 0, 0)
        }
        V3ActionRequest::SummonV3Pet(uid) => {
            (p::V3ActionKind::Status, "summon_pet", *uid, 0, 0, 0)
        }
        V3ActionRequest::UpdateEquipFilter {
            min_tier,
            min_affixes,
            min_gold_affixes,
        } => (
            p::V3ActionKind::UpdateEquipFilter,
            "",
            0,
            *min_tier,
            *min_affixes,
            *min_gold_affixes,
        ),
        V3ActionRequest::UpdateEquipFilterRule(rule) => {
            filter_rule = Some(rule);
            (
                p::V3ActionKind::UpdateEquipFilter,
                "",
                0,
                rule.lowest_checked_tier(),
                rule.min_affixes,
                rule.min_gold_affixes,
            )
        }
        V3ActionRequest::TempEnchant24h {
            item_uid,
            enchant_id,
        } => (
            p::V3ActionKind::TempEnchant24h,
            enchant_id.as_str(),
            *item_uid,
            0,
            0,
            0,
        ),
        V3ActionRequest::TempEnchantOrdinary(what) => {
            (p::V3ActionKind::TempEnchant24h, what.as_str(), 0, 0, 0, 0)
        }
        V3ActionRequest::WearEquipment(uid) => (p::V3ActionKind::WearEquipment, "", *uid, 0, 0, 0),
        V3ActionRequest::TowerChallenge => (p::V3ActionKind::TowerChallenge, "", 0, 0, 0, 0),
        V3ActionRequest::EquipTitle(id) => (p::V3ActionKind::EquipTitle, id.as_str(), 0, 0, 0, 0),
        V3ActionRequest::ListEquipToStall(uid) => {
            (p::V3ActionKind::ListEquipToStall, "", *uid, 0, 0, 0)
        }
        V3ActionRequest::ListStackToStall {
            item_name,
            quantity,
        } => (
            p::V3ActionKind::ListStackToStall,
            item_name.as_str(),
            *quantity,
            0,
            0,
            0,
        ),
        V3ActionRequest::FilterPurify { recipe_id, batches } => (
            p::V3ActionKind::FilterPurify,
            recipe_id.as_str(),
            *batches,
            0,
            0,
            0,
        ),
        V3ActionRequest::AlchemyCraft { recipe_id, batches } => (
            p::V3ActionKind::AlchemyCraft,
            recipe_id.as_str(),
            *batches,
            0,
            0,
            0,
        ),
        V3ActionRequest::MaterialRepair(target) => (
            p::V3ActionKind::MaterialRepair,
            target.as_str(),
            0,
            0,
            0,
            0,
        ),
        V3ActionRequest::LandScrollTravel(map_name) => (
            p::V3ActionKind::LandScrollTravel,
            map_name.as_str(),
            0,
            0,
            0,
            0,
        ),
        V3ActionRequest::RevertBody => (p::V3ActionKind::RevertBody, "", 0, 0, 0, 0),
    };
    let param_str = b.create_string(param_str);
    let body = p::C2sV3Action::create(
        &mut b,
        &p::C2sV3ActionArgs {
            action: kind,
            param_str: Some(param_str),
            param_u64,
            min_tier,
            min_affixes,
            min_gold_affixes,
            filter_auto_recycle: filter_rule.is_some_and(|r| r.auto_recycle),
            filter_match_mode: filter_rule.map_or(0, |r| r.match_mode),
            filter_tier_mask: filter_rule.map_or(0, |r| r.tier_mask),
            filter_slot_mask: filter_rule.map_or(0, |r| r.slot_mask),
            filter_min_level: filter_rule.map_or(0, |r| r.min_level),
            filter_affix_mask: filter_rule.map_or(0, |r| r.affix_mask),
            filter_affix_match_all: filter_rule.is_some_and(|r| r.affix_match_all),
            filter_affix_require_gold: filter_rule.is_some_and(|r| r.affix_require_gold),
            filter_protect_enchanted: filter_rule.map_or(true, |r| r.protect_enchanted),
            filter_protect_enhanced: filter_rule.map_or(true, |r| r.protect_enhanced),
        },
    );
    let wrapper = p::C2sWrapper::create(
        &mut b,
        &p::C2sWrapperArgs {
            msg_type: p::AnyC2s::C2sV3Action,
            msg: Some(body.as_union_value()),
        },
    );
    b.finish_size_prefixed(wrapper, None);
    b.finished_data().to_vec()
}
