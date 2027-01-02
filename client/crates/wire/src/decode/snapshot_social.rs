use super::enum_maps::*;
use super::item_instance::item_instance_from_slot;
use super::snapshot_entity::{profession_label, sparse_items_from_slots};
use crate::proto::wrapper::xlqy3::proto as p;
use xlqy_core::world::*;
use xlqy_core::{
    DialogueChoice, DialogueGlyph, DialogueNodeKind, DialoguePage, DialoguePortraitKind,
    DialoguePresentation, TeamExpMode, TeamItemMode,
};

pub(super) fn skill_entry_from_live(e: p::SkillEntry) -> SkillEntry {
    SkillEntry {
        skill_id: s(e.skill_id()),
        name: s(e.name()),
        level: e.level() as i64,
        cooldown: e.cooldown_ticks() as i64,
        exp: i64::from(e.exp()),
    }
}

pub(super) fn task_variables_from_task_snapshot(
    snapshot: p::S2cTaskSnapshot,
) -> std::collections::BTreeMap<String, i32> {
    snapshot
        .variables()
        .map(|variables| {
            variables
                .iter()
                .filter_map(|variable| {
                    variable
                        .key()
                        .map(|key| (key.to_string(), variable.value()))
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn team_member_from_live(member: p::TeamMember, leader: &str) -> TeamMember {
    let name = s(member.name());
    TeamMember {
        is_leader: !leader.is_empty() && name == leader,
        name,
        level: member.level() as i64,
        prof: profession_label(member.profession().0),
        hp: [member.life() as i64, member.life_max() as i64],
        online_client: xlqy_core::OnlineClient::from_wire(member.online_client().0),
        gender: gender(member.gender().0),
    }
}

pub(super) fn team_from_update(update: p::S2cTeamUpdate) -> TeamSnap {
    let leader = s(update.leader());
    TeamSnap {
        leader: leader.clone(),
        // The current player's identity is applied at the world boundary.
        is_leader: false,
        exp_mode: if update.exp_mode() == 1 {
            TeamExpMode::Shared
        } else {
            TeamExpMode::Exclusive
        },
        item_mode: match update.item_mode() {
            1 => TeamItemMode::Free,
            2 => TeamItemMode::RoundRobin,
            _ => TeamItemMode::Personal,
        },
        members: update
            .members()
            .map(|members| {
                members
                    .iter()
                    .map(|member| team_member_from_live(member, &leader))
                    .collect()
            })
            .unwrap_or_default(),
    }
}

pub(super) fn userdata_from_team_inspection(inspection: p::TeamInspection) -> UserData {
    UserData {
        inspection_kind: match inspection.kind() {
            p::TeamInspectionKind::Attributes => TeamInspectionKind::Attributes,
            p::TeamInspectionKind::Coordinates => TeamInspectionKind::Coordinates,
            p::TeamInspectionKind::Equipment => TeamInspectionKind::Equipment,
            _ => TeamInspectionKind::Unspecified,
        },
        name: s(inspection.name()),
        favor: inspection.favor() as i64,
        level: inspection.level() as i64,
        fame: inspection.fame() as i64,
        partner: s(inspection.partner()),
        prof: profession_label(inspection.profession().0),
        guild: String::new(),
        relation: String::new(),
        location: s(inspection.map_id()),
        x: i64::from(inspection.x()),
        y: i64::from(inspection.y()),
        portrait: inspection.portrait() as i64,
        gender: gender(inspection.gender().0),
        asc_class: inspection.asc_class().0,
        asc_path: inspection.asc_path(),
        exp: inspection.exp(),
        numen: i64::from(inspection.numen()),
        honor: i64::from(inspection.honor()),
        rank: i64::from(inspection.rank()),
        flower: s(inspection.flower()),
        married: inspection.married(),
        master: s(inspection.master()),
        prentice: s(inspection.prentice()),
        details_visible: inspection.details_visible(),
        strength: i64::from(inspection.strength()),
        celerity: i64::from(inspection.celerity()),
        body: i64::from(inspection.body()),
        soul: i64::from(inspection.soul()),
        base_pts: i64::from(inspection.base_pts()),
        attack_wu_xing: i64::from(inspection.attack_wu_xing()),
        defend_wu_xing: i64::from(inspection.defend_wu_xing()),
        phys: [
            i64::from(inspection.phys_atk()),
            i64::from(inspection.phys_def()),
        ],
        magic: [
            i64::from(inspection.magic_atk()),
            i64::from(inspection.magic_def()),
        ],
        fire: [
            i64::from(inspection.fire_atk()),
            i64::from(inspection.fire_def()),
        ],
        thunder: [
            i64::from(inspection.lightning_atk()),
            i64::from(inspection.lightning_def()),
        ],
        ice: [
            i64::from(inspection.ice_atk()),
            i64::from(inspection.ice_def()),
        ],
        poison: [
            i64::from(inspection.poison_atk()),
            i64::from(inspection.poison_def()),
        ],
        accuracy: i64::from(inspection.accuracy()),
        dodge: i64::from(inspection.dodge()),
        life: [
            i64::from(inspection.life()),
            i64::from(inspection.life_max()),
        ],
        thew: [
            i64::from(inspection.thew()),
            i64::from(inspection.thew_max()),
        ],
        mana: [
            i64::from(inspection.mana()),
            i64::from(inspection.mana_max()),
        ],
        equip: sparse_items_from_slots(inspection.equip()),
        bag: sparse_items_from_slots(inspection.bag()),
        gold: i64::try_from(inspection.gold()).unwrap_or(i64::MAX),
    }
}

pub(super) fn friend_from_live(friend: p::FriendEntry) -> FriendRow {
    FriendRow {
        name: s(friend.name()),
        online: friend.online(),
        favor: i64::from(friend.favor()),
        other_favor: i64::from(friend.other_favor()),
        online_client: xlqy_core::OnlineClient::from_wire(friend.online_client().0),
        ..Default::default()
    }
}

pub(super) fn item_from_trade_offer(offer: p::TradeOfferItem) -> Option<ItemInstance> {
    offer.item().and_then(|item| {
        let mut instance = item_instance_from_slot(offer.slot() as usize, item)?;
        instance.i = offer.slot() as i64;
        Some(instance)
    })
}

pub(super) fn trade_from_state(state: p::S2cTradeState) -> TradeSnap {
    if !state.active() {
        return TradeSnap {
            reason: s(state.reason()),
            former_partner: s(state.partner_name()),
            ..Default::default()
        };
    }
    TradeSnap {
        partner: s(state.partner_name()),
        mine: TradeSideSnap {
            gold: state.self_gold() as i64,
            locked: state.self_locked() || state.self_confirmed(),
            confirmed: state.self_confirmed(),
            items: state
                .self_items()
                .map(|items| items.iter().filter_map(item_from_trade_offer).collect())
                .unwrap_or_default(),
        },
        theirs: TradeSideSnap {
            gold: state.partner_gold() as i64,
            locked: state.partner_locked() || state.partner_confirmed(),
            confirmed: state.partner_confirmed(),
            items: state
                .partner_items()
                .map(|items| items.iter().filter_map(item_from_trade_offer).collect())
                .unwrap_or_default(),
        },
        reason: s(state.reason()),
        ..Default::default()
    }
}

pub(super) fn dialogue_convo_from_node(node: p::S2cDialogueNode) -> Option<Convo> {
    if node.kind().0 == 3 {
        return None;
    }
    let choices = node
        .choices()
        .map(|choices| {
            choices
                .iter()
                .map(|choice| DialogueChoice {
                    id: s(choice.id()),
                    label: s(choice.label()),
                    columns: choice
                        .columns()
                        .map(|columns| columns.iter().map(str::to_string).collect())
                        .unwrap_or_default(),
                    source_ordinal: choice.source_ordinal(),
                })
                .collect()
        })
        .unwrap_or_default();
    let presentation = node
        .presentation()
        .map(|presentation| DialoguePresentation {
            portrait_kind: DialoguePortraitKind::from_u8(presentation.portrait_kind().0),
            speaker_text: s(presentation.speaker_text()),
            resolved_portrait: s(presentation.resolved_portrait()),
            portrait_loaded: presentation.portrait_loaded(),
            pages: presentation
                .pages()
                .map(|pages| {
                    pages
                        .iter()
                        .map(|page| DialoguePage {
                            source_start: page.source_start(),
                            source_end: page.source_end(),
                            plain_text: s(page.plain_text()),
                            glyphs: page
                                .glyphs()
                                .map(|glyphs| {
                                    glyphs
                                        .iter()
                                        .map(|glyph| DialogueGlyph {
                                            source_offset: glyph.source_offset(),
                                            x: glyph.x(),
                                            line: glyph.line(),
                                            advance: glyph.advance(),
                                            font_index: glyph.font_index(),
                                            color_rgb: glyph.color_rgb(),
                                        })
                                        .collect()
                                })
                                .unwrap_or_default(),
                        })
                        .collect()
                })
                .unwrap_or_default(),
        })
        .unwrap_or_default();
    Some(Convo {
        interaction_id: s(node.interaction_id()),
        node_id: s(node.node_id()),
        npc_id: s(node.npc_id()),
        kind: DialogueNodeKind::from_u8(node.kind().0),
        speaker: s(node.speaker()),
        portrait: s(node.portrait()),
        text: s(node.text()),
        choices,
        input_max_bytes: node.input_max_bytes(),
        requires_response: node.requires_response(),
        allow_cancel: node.allow_cancel(),
        password_input: node.password_input(),
        presentation,
    })
}

/// Map an optional fbs vector of `T` through `f`, or `Vec::new()` when absent.
pub(super) fn conv_vec<'a, T, U>(
    o: Option<flatbuffers::Vector<'a, T>>,
    f: fn(<T as flatbuffers::Follow<'a>>::Inner) -> U,
) -> Vec<U>
where
    T: flatbuffers::Follow<'a>,
{
    o.map(|v| v.iter().map(f).collect()).unwrap_or_default()
}

// ── leaf tables ──
