//! Dialogue, task, economy, trade, team, friend, guild, ranking, and assistant S2C decoders.

use super::super::assistant_codec::*;
use super::super::enum_maps::*;
use super::super::payload_helpers::*;
use anyhow::{anyhow, Result};

pub(super) fn decode_s2c(wrapper: S2cWrapper<'_>) -> Result<S2cMsg> {
    match wrapper.msg_type() {
        AnyS2c::S2cDialogueNode => {
            let m = wrapper
                .msg_as_s2c_dialogue_node()
                .ok_or_else(|| anyhow!("missing S2cDialogueNode"))?;
            let choices = m
                .choices()
                .map(|values| {
                    values
                        .iter()
                        .map(|choice| ModelDialogueChoice {
                            id: choice.id().unwrap_or("").to_string(),
                            label: choice.label().unwrap_or("").to_string(),
                            columns: choice
                                .columns()
                                .map(|values| values.iter().map(str::to_string).collect())
                                .unwrap_or_default(),
                            source_ordinal: choice.source_ordinal(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let presentation = m
                .presentation()
                .map(|presentation| ModelDialoguePresentation {
                    portrait_kind: ModelDialoguePortraitKind::from_u8(
                        presentation.portrait_kind().0,
                    ),
                    speaker_text: presentation.speaker_text().unwrap_or("").to_string(),
                    resolved_portrait: presentation.resolved_portrait().unwrap_or("").to_string(),
                    portrait_loaded: presentation.portrait_loaded(),
                    pages: presentation
                        .pages()
                        .map(|pages| {
                            pages
                                .iter()
                                .map(|page| ModelDialoguePage {
                                    source_start: page.source_start(),
                                    source_end: page.source_end(),
                                    plain_text: page.plain_text().unwrap_or("").to_string(),
                                    glyphs: page
                                        .glyphs()
                                        .map(|glyphs| {
                                            glyphs
                                                .iter()
                                                .map(|glyph| ModelDialogueGlyph {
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
            Ok(S2cMsg::DialogueNode {
                interaction_id: m.interaction_id().unwrap_or("").to_string(),
                node_id: m.node_id().unwrap_or("").to_string(),
                npc_id: m.npc_id().unwrap_or("").to_string(),
                kind: ModelDialogueNodeKind::from_u8(m.kind().0),
                speaker: m.speaker().unwrap_or("").to_string(),
                portrait: m.portrait().unwrap_or("").to_string(),
                text: m.text().unwrap_or("").to_string(),
                choices,
                input_max_bytes: m.input_max_bytes(),
                requires_response: m.requires_response(),
                allow_cancel: m.allow_cancel(),
                password_input: m.password_input(),
                presentation,
            })
        }
        AnyS2c::S2cTaskSnapshot => {
            let m = wrapper
                .msg_as_s2c_task_snapshot()
                .ok_or_else(|| anyhow!("missing S2cTaskSnapshot"))?;
            let records = m
                .records()
                .map(|values| {
                    values
                        .iter()
                        .map(|record| ModelTaskLifecycleRecord {
                            id: record.id().unwrap_or("").to_string(),
                            title: record.title().unwrap_or("").to_string(),
                            status: ModelTaskLifecycleStatus::from_u8(record.status().0),
                            step: record.step(),
                            cycle: record.cycle(),
                            completion_count: record.completion_count(),
                            repeatable: record.repeatable(),
                            failure_reason: record.failure_reason().unwrap_or("").to_string(),
                            revision: record.revision(),
                            task_type: record.task_type().unwrap_or("").to_string(),
                            npc_names: record
                                .npc_names()
                                .map(|names| names.iter().map(|name| name.to_string()).collect())
                                .unwrap_or_default(),
                            requirement_text: record.requirement_text().unwrap_or("").to_string(),
                            description: record.description().unwrap_or("").to_string(),
                            reward_text: record.reward_text().unwrap_or("").to_string(),
                            activity: record.activity(),
                            activity_map: record.activity_map().unwrap_or("").to_string(),
                            hierarchy: record
                                .hierarchy()
                                .map(|levels| levels.iter().map(str::to_string).collect())
                                .unwrap_or_default(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let objectives = m
                .objectives()
                .map(|values| {
                    values
                        .iter()
                        .map(|objective| ModelTaskObjectiveRecord {
                            id: objective.id().unwrap_or("").to_string(),
                            task_id: objective.task_id().unwrap_or("").to_string(),
                            cycle: objective.cycle(),
                            step: objective.step(),
                            kind: ModelTaskObjectiveKind::from_u8(objective.kind().0),
                            target: objective.target().unwrap_or("").to_string(),
                            required: objective.required(),
                            progress: objective.progress(),
                            complete: objective.complete(),
                            revision: objective.revision(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::TaskSnapshot {
                transition_seq: m.transition_seq(),
                server_time_epoch_seconds: m.server_time_epoch_seconds(),
                records,
                objectives,
                variables: decode_task_values(m.variables()),
                strings: m
                    .strings()
                    .map(|values| {
                        values
                            .iter()
                            .map(|entry| {
                                (
                                    entry.key().unwrap_or("").to_string(),
                                    entry.value().unwrap_or("").to_string(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                source_logs: decode_task_values(m.source_logs()),
                source_kill_counts: m
                    .source_kill_counts()
                    .map(|values| {
                        values
                            .iter()
                            .map(|entry| (entry.key().unwrap_or("").to_string(), entry.value()))
                            .collect()
                    })
                    .unwrap_or_default(),
                timers: m
                    .timers()
                    .map(|values| {
                        values
                            .iter()
                            .map(|timer| ModelTaskPresentationTimer {
                                id: timer.id().unwrap_or("").to_string(),
                                task_id: timer.task_id().unwrap_or("").to_string(),
                                cycle: timer.cycle(),
                                step: timer.step(),
                                duration_seconds: timer.duration_seconds(),
                                source_key: timer.source_key().unwrap_or("").to_string(),
                                started_at_epoch_seconds: timer.started_at_epoch_seconds(),
                                deadline_epoch_seconds: timer.deadline_epoch_seconds(),
                                reliability_deviation: timer.reliability_deviation(),
                                revision: timer.revision(),
                            })
                            .collect()
                    })
                    .unwrap_or_default(),
                first_inventory_counts: m
                    .first_inventory_counts()
                    .map(|values| {
                        values
                            .iter()
                            .map(|entry| (entry.key().unwrap_or("").to_string(), entry.value()))
                            .collect()
                    })
                    .unwrap_or_default(),
            })
        }
        AnyS2c::S2cVendingView => {
            let m = wrapper
                .msg_as_s2c_vending_view()
                .ok_or_else(|| anyhow!("missing S2cVendingView"))?;
            let listings = m
                .listings()
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|listing| {
                            Some(ModelVendingListing {
                                slot: listing.slot(),
                                item: listing.item().and_then(model_item_slot)?,
                                unit_price: listing.unit_price(),
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::VendingView {
                seller_id: m.seller_id().unwrap_or("").to_string(),
                seller_name: m.seller_name().unwrap_or("").to_string(),
                advertisement: m.advertisement().unwrap_or("").to_string(),
                listings,
            })
        }
        AnyS2c::S2cVendingResult => {
            let m = wrapper
                .msg_as_s2c_vending_result()
                .ok_or_else(|| anyhow!("missing S2cVendingResult"))?;
            Ok(S2cMsg::VendingResult {
                command: ModelVendingCommand::from_u8(m.command().0),
                ok: m.ok(),
                reason: m.reason().unwrap_or("").to_string(),
                seller_id: m.seller_id().unwrap_or("").to_string(),
                slot: m.slot(),
                item_name: m.item_name().unwrap_or("").to_string(),
                quantity: m.quantity(),
                unit_price: m.unit_price(),
                total_price: m.total_price(),
                gold: m.gold(),
                on_sale: m.on_sale(),
                advertisement: m.advertisement().unwrap_or("").to_string(),
                buyer_name: m.buyer_name().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cVendingWords => {
            let m = wrapper
                .msg_as_s2c_vending_words()
                .ok_or_else(|| anyhow!("missing S2cVendingWords"))?;
            let words = m
                .words()
                .map(|values| {
                    values
                        .iter()
                        .map(|row| ModelVendingWord {
                            author: row.author().unwrap_or("").to_string(),
                            word: row.word().unwrap_or("").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::VendingWords {
                seller_id: m.seller_id().unwrap_or("").to_string(),
                seller_name: m.seller_name().unwrap_or("").to_string(),
                words,
            })
        }
        AnyS2c::S2cTradeInvitation => {
            let m = wrapper
                .msg_as_s2c_trade_invitation()
                .ok_or_else(|| anyhow!("missing S2cTradeInvitation"))?;
            Ok(S2cMsg::TradeInvitation {
                requester_id: m.requester_id().unwrap_or("").to_string(),
                requester_name: m.requester_name().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cTradeState => {
            let m = wrapper
                .msg_as_s2c_trade_state()
                .ok_or_else(|| anyhow!("missing S2cTradeState"))?;
            let self_items = m
                .self_items()
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|offer| {
                            Some(ModelTradeOfferItem {
                                slot: offer.slot(),
                                item: offer.item().and_then(model_item_slot)?,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            let partner_items = m
                .partner_items()
                .map(|values| {
                    values
                        .iter()
                        .filter_map(|offer| {
                            Some(ModelTradeOfferItem {
                                slot: offer.slot(),
                                item: offer.item().and_then(model_item_slot)?,
                            })
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::TradeState {
                active: m.active(),
                completed: m.completed(),
                session_id: m.session_id().unwrap_or("").to_string(),
                partner_name: m.partner_name().unwrap_or("").to_string(),
                self_items,
                partner_items,
                self_gold: m.self_gold(),
                partner_gold: m.partner_gold(),
                self_locked: m.self_locked(),
                partner_locked: m.partner_locked(),
                self_confirmed: m.self_confirmed(),
                partner_confirmed: m.partner_confirmed(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cCraftResult => {
            let m = wrapper
                .msg_as_s2c_craft_result()
                .ok_or_else(|| anyhow!("missing S2cCraftResult"))?;
            Ok(S2cMsg::CraftResult {
                phase: ModelCraftPhase::from_u8(m.phase().0),
                ok: m.ok(),
                action: m.action(),
                operation: m.operation().unwrap_or("").to_string(),
                recipe: m.recipe().unwrap_or("").to_string(),
                output: m.output_item().unwrap_or("").to_string(),
                quantity: m.quantity(),
                consumed: m
                    .consumed()
                    .map(|values| values.iter().map(str::to_string).collect())
                    .unwrap_or_default(),
                reason: m.reason().unwrap_or("").to_string(),
                delay_seconds: m.delay_seconds(),
                gold: m.gold(),
                numen: m.numen(),
                skill_name: m.skill_name().unwrap_or("").to_string(),
                skill_level: m.skill_level(),
                skill_exp: m.skill_exp(),
                remaining: m.remaining(),
            })
        }
        AnyS2c::S2cGoldUpdate => {
            let m = wrapper
                .msg_as_s2c_gold_update()
                .ok_or_else(|| anyhow!("missing S2cGoldUpdate"))?;
            Ok(S2cMsg::GoldUpdate {
                gold: m.gold(),
                store_gold: m.store_gold(),
            })
        }
        AnyS2c::S2cShopList => {
            let m = wrapper
                .msg_as_s2c_shop_list()
                .ok_or_else(|| anyhow!("missing S2cShopList"))?;
            let items = m
                .items()
                .map(|values| {
                    values
                        .iter()
                        .map(|item| ModelShopItemView {
                            item_id: item.item_id().unwrap_or("").to_string(),
                            item_name: item.item_name().unwrap_or("").to_string(),
                            unit_price: item.unit_price(),
                            currency: ModelShopCurrency::from_u8(item.currency().0),
                            stock: item.stock(),
                            available: item.available(),
                            hud_x: item.hud_x(),
                            hud_y: item.hud_y(),
                            configured_quantity: item.configured_quantity(),
                            item_class: item.item_class(),
                            quality: item.quality(),
                            wu_xing: RustWuXing::from_u8(item.wu_xing().0),
                            bound: item.bound(),
                            appearance_flags: item.appearance_flags(),
                            expires_at_day: item.expires_at_day(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::ShopList {
                shop_id: m.shop_id().unwrap_or("").to_string(),
                kind: ModelShopKind::from_u8(m.kind().0),
                npc_id: m.npc_id().unwrap_or("").to_string(),
                npc_name: m.npc_name().unwrap_or("").to_string(),
                items,
            })
        }
        AnyS2c::S2cShopResult => {
            let m = wrapper
                .msg_as_s2c_shop_result()
                .ok_or_else(|| anyhow!("missing S2cShopResult"))?;
            Ok(S2cMsg::ShopResult {
                ok: m.ok(),
                reason: m.reason().unwrap_or("").to_string(),
                shop_id: m.shop_id().unwrap_or("").to_string(),
                item_name: m.item_name().unwrap_or("").to_string(),
                quantity: m.quantity(),
                currency: ModelShopCurrency::from_u8(m.currency().0),
                unit_price: m.unit_price(),
                total_price: m.total_price(),
                gold: m.gold(),
                store_gold: m.store_gold(),
                item_gold: m.item_gold(),
            })
        }
        AnyS2c::S2cTeamUpdate => {
            let m = wrapper
                .msg_as_s2c_team_update()
                .ok_or_else(|| anyhow!("missing S2cTeamUpdate"))?;
            let leader = m.leader().unwrap_or("").to_string();
            let members = m
                .members()
                .map(|v| {
                    v.iter()
                        .map(|tm| crate::models::TeamMember {
                            name: tm.name().unwrap_or("").to_string(),
                            level: tm.level(),
                            profession: crate::models::Profession::from_u8(tm.profession().0),
                            life: tm.life(),
                            life_max: tm.life_max(),
                            online_client: crate::models::ClientKind::from_u8(tm.online_client().0),
                            gender: if tm.gender().0 == 2 {
                                ModelGender::Female
                            } else {
                                ModelGender::Male
                            },
                        })
                        .collect()
                })
                .unwrap_or_default();
            let inspection = m.inspection().map(model_team_inspection).map(Box::new);
            Ok(S2cMsg::TeamUpdate {
                leader,
                members,
                exp_mode: m.exp_mode(),
                item_mode: m.item_mode(),
                inspection,
            })
        }
        AnyS2c::S2cTeamInvitation => {
            let m = wrapper
                .msg_as_s2c_team_invitation()
                .ok_or_else(|| anyhow!("missing S2cTeamInvitation"))?;
            Ok(S2cMsg::TeamInvitation {
                leader: m.leader().unwrap_or("").to_string(),
                active: m.active(),
            })
        }
        AnyS2c::S2cTeamApplication => {
            let m = wrapper
                .msg_as_s2c_team_application()
                .ok_or_else(|| anyhow!("missing S2cTeamApplication"))?;
            Ok(S2cMsg::TeamApplication {
                applicant: m.applicant().unwrap_or("").to_string(),
                active: m.active(),
            })
        }
        AnyS2c::S2cPlayerHit => {
            let m = wrapper
                .msg_as_s2c_player_hit()
                .ok_or_else(|| anyhow!("missing S2cPlayerHit"))?;
            Ok(S2cMsg::PlayerHit {
                target: m.target_name().unwrap_or("").to_string(),
                attacker: m.attacker_name().unwrap_or("").to_string(),
                damage: m.damage(),
                element: RustWuXing::from_u8(m.element().0),
                is_crit: m.is_crit(),
                is_miss: m.is_miss(),
            })
        }
        AnyS2c::S2cQuestResult => {
            let m = wrapper
                .msg_as_s2c_quest_result()
                .ok_or_else(|| anyhow!("missing S2cQuestResult"))?;
            Ok(S2cMsg::QuestResult {
                npc_name: m.npc_name().unwrap_or("").to_string(),
                messages: m
                    .messages()
                    .map(|values| values.iter().map(str::to_string).collect())
                    .unwrap_or_default(),
                items: m
                    .items_given()
                    .map(|values| {
                        values
                            .iter()
                            .map(|item| (item.name().unwrap_or("").to_string(), item.quantity()))
                            .collect()
                    })
                    .unwrap_or_default(),
                exp: m.exp_gained(),
                gold_delta: m.gold_delta(),
                gold: m.gold(),
            })
        }
        AnyS2c::S2cFriendList => {
            let m = wrapper
                .msg_as_s2c_friend_list()
                .ok_or_else(|| anyhow!("missing S2cFriendList"))?;
            let friends = m
                .friends()
                .map(|values| {
                    values
                        .iter()
                        .map(|friend| crate::models::FriendEntry {
                            name: friend.name().unwrap_or("").to_string(),
                            online: friend.online(),
                            map: friend.map().unwrap_or("").to_string(),
                            favor: friend.favor(),
                            other_favor: friend.other_favor(),
                            online_client: crate::models::ClientKind::from_u8(
                                friend.online_client().0,
                            ),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::FriendList { friends })
        }
        AnyS2c::S2cFriendProfile => {
            let m = wrapper
                .msg_as_s2c_friend_profile()
                .ok_or_else(|| anyhow!("missing S2cFriendProfile"))?;
            Ok(S2cMsg::FriendProfile {
                name: m.name().unwrap_or("").to_string(),
                favor: m.favor(),
                level: m.level(),
                fame: m.fame(),
                partner: m.partner().unwrap_or("").to_string(),
                profession: m.profession().unwrap_or("").to_string(),
                guild: m.guild().unwrap_or("").to_string(),
                relation: m.relation().unwrap_or("").to_string(),
                location: m.location().unwrap_or("").to_string(),
                portrait: m.portrait(),
                gender: match m.gender().0 {
                    2 => ModelGender::Female,
                    _ => ModelGender::Male,
                },
                married: m.married(),
            })
        }
        AnyS2c::S2cFriendInvitation => {
            let m = wrapper
                .msg_as_s2c_friend_invitation()
                .ok_or_else(|| anyhow!("missing S2cFriendInvitation"))?;
            Ok(S2cMsg::FriendInvitation {
                requester: m.requester().unwrap_or("").to_string(),
                active: m.active(),
            })
        }
        AnyS2c::S2cFriendRelations => {
            let m = wrapper
                .msg_as_s2c_friend_relations()
                .ok_or_else(|| anyhow!("missing S2cFriendRelations"))?;
            Ok(S2cMsg::FriendRelations {
                enemies: m
                    .enemies()
                    .map(|values| values.iter().map(str::to_string).collect())
                    .unwrap_or_default(),
                blocked: m
                    .blocked()
                    .map(|values| values.iter().map(str::to_string).collect())
                    .unwrap_or_default(),
            })
        }
        AnyS2c::S2cDuelResult => {
            let m = wrapper
                .msg_as_s2c_duel_result()
                .ok_or_else(|| anyhow!("missing S2cDuelResult"))?;
            Ok(S2cMsg::DuelResult {
                winner: m.winner().unwrap_or("").to_string(),
                loser: m.loser().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cPkUpdate => {
            let m = wrapper
                .msg_as_s2c_pk_update()
                .ok_or_else(|| anyhow!("missing S2cPkUpdate"))?;
            Ok(S2cMsg::PkUpdate {
                pk: m.pk(),
                honor: m.honor(),
                fame: m.fame(),
                feud_lock_remaining_ms: m.feud_lock_remaining_ms(),
                is_red: m.is_red(),
            })
        }
        AnyS2c::S2cGuildInfo => {
            let m = wrapper
                .msg_as_s2c_guild_info()
                .ok_or_else(|| anyhow!("missing S2cGuildInfo"))?;
            let members = m
                .members()
                .map(|values| {
                    values
                        .iter()
                        .map(|member| ModelGuildMemberView {
                            name: member.name().unwrap_or("").to_string(),
                            rank: member.rank().unwrap_or("").to_string(),
                            title: member.title().unwrap_or("").to_string(),
                            level: member.level(),
                            online: member.online(),
                            contribution: member.contribution(),
                            online_client: crate::models::ClientKind::from_u8(
                                member.online_client().0,
                            ),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let notices = m
                .notices()
                .map(|values| {
                    values
                        .iter()
                        .map(|notice| ModelGuildNoticeView {
                            id: notice.id(),
                            author: notice.author().unwrap_or("").to_string(),
                            text: notice.text().unwrap_or("").to_string(),
                            created_at_unix_ms: notice.created_at_unix_ms(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::GuildInfo {
                revision: m.revision(),
                scope: model_guild_view_scope(m.scope())?,
                name: m.name().unwrap_or("").to_string(),
                master: m.master().unwrap_or("").to_string(),
                level: m.level(),
                exp: m.exp(),
                fame: m.fame(),
                money: m.money(),
                members,
                notices,
            })
        }
        AnyS2c::S2cGuildUpdate => {
            let m = wrapper
                .msg_as_s2c_guild_update()
                .ok_or_else(|| anyhow!("missing S2cGuildUpdate"))?;
            Ok(S2cMsg::GuildUpdate {
                name: m.name().unwrap_or("").to_string(),
                level: m.level(),
                exp: m.exp(),
                fame: m.fame(),
                money: m.money(),
                member_count: m.member_count() as usize,
            })
        }
        AnyS2c::S2cGuildMemberDelta => {
            let m = wrapper
                .msg_as_s2c_guild_member_delta()
                .ok_or_else(|| anyhow!("missing S2cGuildMemberDelta"))?;
            let member = m.member().map(|member| ModelGuildMemberView {
                name: member.name().unwrap_or("").to_string(),
                rank: member.rank().unwrap_or("").to_string(),
                title: member.title().unwrap_or("").to_string(),
                level: member.level(),
                online: member.online(),
                contribution: member.contribution(),
                online_client: crate::models::ClientKind::from_u8(member.online_client().0),
            });
            Ok(S2cMsg::GuildMemberDelta {
                guild_name: m.guild_name().unwrap_or("").to_string(),
                revision: m.revision(),
                kind: model_guild_member_delta_kind(m.kind())?,
                member,
                member_name: m.member_name().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cGuildNoticeDelta => {
            let m = wrapper
                .msg_as_s2c_guild_notice_delta()
                .ok_or_else(|| anyhow!("missing S2cGuildNoticeDelta"))?;
            let notice = m.notice().map(|notice| ModelGuildNoticeView {
                id: notice.id(),
                author: notice.author().unwrap_or("").to_string(),
                text: notice.text().unwrap_or("").to_string(),
                created_at_unix_ms: notice.created_at_unix_ms(),
            });
            Ok(S2cMsg::GuildNoticeDelta {
                guild_name: m.guild_name().unwrap_or("").to_string(),
                revision: m.revision(),
                kind: model_guild_notice_delta_kind(m.kind())?,
                notice,
                notice_id: m.notice_id(),
            })
        }
        AnyS2c::S2cGuildInvitation => {
            let m = wrapper
                .msg_as_s2c_guild_invitation()
                .ok_or_else(|| anyhow!("missing S2cGuildInvitation"))?;
            Ok(S2cMsg::GuildInvitation {
                request_id: m.request_id(),
                guild_name: m.guild_name().unwrap_or("").to_string(),
                inviter: m.inviter().unwrap_or("").to_string(),
                expires_at_unix_ms: m.expires_at_unix_ms(),
                guild_revision: m.guild_revision(),
            })
        }
        AnyS2c::S2cGuildApplication => {
            let m = wrapper
                .msg_as_s2c_guild_application()
                .ok_or_else(|| anyhow!("missing S2cGuildApplication"))?;
            Ok(S2cMsg::GuildApplication {
                request_id: m.request_id(),
                guild_name: m.guild_name().unwrap_or("").to_string(),
                applicant: m.applicant().unwrap_or("").to_string(),
                applicant_level: m.applicant_level(),
                expires_at_unix_ms: m.expires_at_unix_ms(),
            })
        }
        AnyS2c::S2cGuildCommandResult => {
            let m = wrapper
                .msg_as_s2c_guild_command_result()
                .ok_or_else(|| anyhow!("missing S2cGuildCommandResult"))?;
            Ok(S2cMsg::GuildCommandResult {
                client_request_id: m.client_request_id(),
                operation: model_guild_operation(m.operation())?,
                ok: m.ok(),
                reason: m.reason().unwrap_or("").to_string(),
                guild_revision: m.guild_revision(),
            })
        }
        AnyS2c::S2cMarryResult => {
            let m = wrapper
                .msg_as_s2c_marry_result()
                .ok_or_else(|| anyhow!("missing S2cMarryResult"))?;
            Ok(S2cMsg::MarryResult {
                ok: m.ok(),
                partner: m.partner().unwrap_or("").to_string(),
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cAscendResult => {
            let m = wrapper
                .msg_as_s2c_ascend_result()
                .ok_or_else(|| anyhow!("missing S2cAscendResult"))?;
            let new_class = match m.new_class().0 {
                1 => ModelAscClass::First,
                2 => ModelAscClass::Second,
                3 => ModelAscClass::Third,
                4 => ModelAscClass::Fourth,
                5 => ModelAscClass::Fifth,
                _ => ModelAscClass::Mortal,
            };
            Ok(S2cMsg::AscendResult {
                ok: m.ok(),
                new_class,
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cTopTen => {
            let message = wrapper
                .msg_as_s2c_top_ten()
                .ok_or_else(|| anyhow!("missing S2cTopTen"))?;
            let rows = message
                .rows()
                .map(|values| {
                    values
                        .iter()
                        .map(|row| ModelTopTenRow {
                            item0: row.item0().unwrap_or("").to_string(),
                            item1: row.item1().unwrap_or("").to_string(),
                            item2: row.item2().unwrap_or("").to_string(),
                            item3: row.item3().unwrap_or("").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::TopTen {
                category: message.category(),
                rows,
            })
        }
        AnyS2c::S2cCreateCharResult => {
            let message = wrapper
                .msg_as_s2c_create_char_result()
                .ok_or_else(|| anyhow!("missing S2cCreateCharResult"))?;
            Ok(S2cMsg::CreateCharResult {
                ok: message.ok(),
                reason: message.reason().unwrap_or("").to_string(),
                character: message.character().map(model_char_brief),
            })
        }
        AnyS2c::S2cDeleteCharResult => {
            let message = wrapper
                .msg_as_s2c_delete_char_result()
                .ok_or_else(|| anyhow!("missing S2cDeleteCharResult"))?;
            Ok(S2cMsg::DeleteCharResult {
                ok: message.ok(),
                reason: message.reason().unwrap_or("").to_string(),
                name: message.name().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cDiagnosticLogRequest => {
            let message = wrapper
                .msg_as_s2c_diagnostic_log_request()
                .ok_or_else(|| anyhow!("missing S2cDiagnosticLogRequest"))?;
            Ok(S2cMsg::DiagnosticLogRequest {
                request_id: message.request_id().unwrap_or("").to_string(),
                upload_url: message.upload_url().unwrap_or("").to_string(),
                token: message.token().unwrap_or("").to_string(),
                expires_unix_ms: message.expires_unix_ms(),
                max_bytes: message.max_bytes(),
                include: message.include().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cSelectCharFail => {
            let message = wrapper
                .msg_as_s2c_select_char_fail()
                .ok_or_else(|| anyhow!("missing S2cSelectCharFail"))?;
            Ok(S2cMsg::SelectCharFail {
                reason: message.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cAssistantSnapshot => {
            let message = wrapper
                .msg_as_s2c_assistant_snapshot()
                .ok_or_else(|| anyhow!("missing S2cAssistantSnapshot"))?;
            let validated_config = message
                .validated_config()
                .map(stored_assistant_config_from_gen)
                .unwrap_or_default();
            let statistics = message
                .statistics()
                .map(assistant_statistics_from_gen)
                .unwrap_or_default();
            Ok(S2cMsg::AssistantSnapshot {
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                phase: assistant_phase_from_gen(message.phase()),
                reason: assistant_stop_reason_from_gen(message.reason()),
                target_entity_id: message.target_entity_id().unwrap_or("").to_string(),
                current_skill_id: message.current_skill_id().unwrap_or("").to_string(),
                started_at_server_ms: message.started_at_server_ms(),
                config_version: message.config_version(),
                validated_config,
                statistics,
                run_checkbox_checked: message.run_checkbox_checked(),
            })
        }
        AnyS2c::S2cAssistantStateChanged => {
            let message = wrapper
                .msg_as_s2c_assistant_state_changed()
                .ok_or_else(|| anyhow!("missing S2cAssistantStateChanged"))?;
            Ok(S2cMsg::AssistantStateChanged {
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                phase: assistant_phase_from_gen(message.phase()),
                reason: assistant_stop_reason_from_gen(message.reason()),
                target_entity_id: message.target_entity_id().unwrap_or("").to_string(),
                current_skill_id: message.current_skill_id().unwrap_or("").to_string(),
                changed_at_server_ms: message.changed_at_server_ms(),
                run_checkbox_checked: message.run_checkbox_checked(),
            })
        }
        AnyS2c::S2cAssistantControlResult => {
            let message = wrapper
                .msg_as_s2c_assistant_control_result()
                .ok_or_else(|| anyhow!("missing S2cAssistantControlResult"))?;
            Ok(S2cMsg::AssistantControlResult {
                client_request_id: message.client_request_id(),
                run_id: message.run_id(),
                runtime_revision: message.runtime_revision(),
                config_revision: message.config_revision(),
                kind: assistant_control_result_from_gen(message.kind()),
                reason: message.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cAssistantConfigChanged => {
            let message = wrapper
                .msg_as_s2c_assistant_config_changed()
                .ok_or_else(|| anyhow!("missing S2cAssistantConfigChanged"))?;
            Ok(S2cMsg::AssistantConfigChanged {
                config_revision: message.config_revision(),
                config_version: message.config_version(),
                validated_config: message
                    .validated_config()
                    .map(stored_assistant_config_from_gen)
                    .unwrap_or_default(),
                changed_at_server_ms: message.changed_at_server_ms(),
            })
        }
        _ => unreachable!("dispatched by s2c_decode::decode_s2c"),
    }
}
