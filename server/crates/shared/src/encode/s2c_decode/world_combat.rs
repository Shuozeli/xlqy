//! World, auth, movement, NPC, combat, presentation, inventory, and skill S2C decoders.

use super::super::enum_maps::*;
use super::super::payload_helpers::*;
use anyhow::{anyhow, bail, Result};

pub(super) fn decode_s2c(wrapper: S2cWrapper<'_>) -> Result<S2cMsg> {
    match wrapper.msg_type() {
        AnyS2c::S2cLoginOk => {
            let m = wrapper
                .msg_as_s2c_login_ok()
                .ok_or_else(|| anyhow!("missing S2cLoginOk"))?;
            let chars = m
                .chars()
                .map(|v| v.iter().map(model_char_brief).collect())
                .unwrap_or_default();
            Ok(S2cMsg::LoginOk { chars })
        }
        AnyS2c::S2cLoginFail => {
            let m = wrapper
                .msg_as_s2c_login_fail()
                .ok_or_else(|| anyhow!("missing S2cLoginFail"))?;
            Ok(S2cMsg::LoginFail {
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cEnterMap => {
            let m = wrapper
                .msg_as_s2c_enter_map()
                .ok_or_else(|| anyhow!("missing S2cEnterMap"))?;
            anyhow::ensure!(
                m.direction().is_none_or(|value| value <= 7),
                "invalid placement direction"
            );
            let npcs = m
                .npcs()
                .map(|v| v.iter().map(model_npc_view).collect())
                .unwrap_or_default();
            let items = m
                .items()
                .map(|v| v.iter().map(model_floor_item).collect())
                .unwrap_or_default();
            let portals = m
                .portals()
                .map(|v| {
                    v.iter()
                        .map(|portal| crate::models::MapPortalView {
                            x: portal.x(),
                            y: portal.y(),
                            to: portal.to().unwrap_or("").to_string(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            Ok(S2cMsg::EnterMap {
                map_id: m.map_id().unwrap_or("").to_string(),
                x: m.x(),
                y: m.y(),
                direction: m.direction(),
                npcs,
                items,
                pk_mode: m.pk_mode(),
                portals,
            })
        }
        AnyS2c::S2cMapPkMode => {
            let m = wrapper
                .msg_as_s2c_map_pk_mode()
                .ok_or_else(|| anyhow!("missing S2cMapPkMode"))?;
            Ok(S2cMsg::MapPkMode {
                map_id: m.map_id().unwrap_or("").to_string(),
                pk_mode: m.pk_mode(),
            })
        }
        AnyS2c::S2cStateUpdate => {
            let m = wrapper
                .msg_as_s2c_state_update()
                .ok_or_else(|| anyhow!("missing StateUpdate"))?;
            let status_effects = m
                .status_effects()
                .map(|effects| {
                    effects
                        .iter()
                        .map(|effect| {
                            let kind = match effect.kind() {
                                1 => crate::models::StatusEffectKind::SelfSkill,
                                2 => crate::models::StatusEffectKind::ReceivedSkill,
                                3 => crate::models::StatusEffectKind::System,
                                value => bail!("invalid status effect kind {value}"),
                            };
                            Ok(ModelActiveStatusEffect {
                                kind,
                                effect_id: effect.effect_id().unwrap_or("").to_string(),
                                level: effect.level(),
                                remaining_seconds: effect.remaining_seconds(),
                                hint: effect
                                    .hint()
                                    .map(|lines| lines.iter().map(str::to_string).collect())
                                    .unwrap_or_default(),
                            })
                        })
                        .collect::<Result<Vec<_>>>()
                })
                .transpose()?
                .unwrap_or_default();
            Ok(S2cMsg::StateUpdate {
                life: m.life(),
                life_max: m.life_max(),
                mana: m.mana(),
                mana_max: m.mana_max(),
                thew: m.thew(),
                thew_max: m.thew_max(),
                dander: m.dander(),
                level: m.level(),
                exp: m.exp(),
                speed: m.speed(),
                mounted: m.mounted(),
                mount_id: m.mount_id(),
                dead: m.dead(),
                item_locked: m.item_locked(),
                on_sale: m.on_sale(),
                sale_ad: m.sale_ad().unwrap_or("").to_string(),
                asc_class: ascension_class_from_gen(m.asc_class())?,
                asc_path: match m.asc_path() {
                    0 => ModelAscPath::None,
                    1 => ModelAscPath::Immortal,
                    2 => ModelAscPath::Demon,
                    value => bail!("invalid ascension path {value}"),
                },
                profession: match m.profession() {
                    0 => crate::models::Profession::None,
                    1 => crate::models::Profession::Buddhist,
                    2 => crate::models::Profession::Taoist,
                    3 => crate::models::Profession::Scholar,
                    value => bail!("invalid profession {value}"),
                },
                recover_life: m.recover_life(),
                recover_thew: m.recover_thew(),
                recover_mana: m.recover_mana(),
                recover_dander: m.recover_dander(),
                dander_max: m.dander_max(),
                status_effects,
                control: crate::models::ControlTimers {
                    speed_seconds: m.speed_seconds().max(0),
                    fixup_seconds: m.fixup_seconds().max(0),
                    faint_seconds: m.faint_seconds().max(0),
                    hide_seconds: m.hide_seconds().max(0),
                    find_hide_seconds: m.find_hide_seconds().max(0),
                    immunity_seconds: m.immunity_seconds().max(0),
                    speed_change: m.speed_change().signum(),
                },
            })
        }
        AnyS2c::S2cMoveResult => {
            let m = wrapper
                .msg_as_s2c_move_result()
                .ok_or_else(|| anyhow!("missing MoveResult"))?;
            Ok(S2cMsg::MoveResult {
                x: m.x(),
                y: m.y(),
                accepted: m.accepted(),
            })
        }
        AnyS2c::S2cMoveAck => {
            let m = wrapper
                .msg_as_s2c_move_ack()
                .ok_or_else(|| anyhow!("missing S2cMoveAck"))?;
            Ok(S2cMsg::MoveAck {
                ack: ModelMoveAck {
                    acked_client_move_seq: m.acked_client_move_seq(),
                    server_move_seq: m.server_move_seq(),
                    server_time_ms: m.server_time_ms(),
                    map_id: m.map_id().unwrap_or("").to_string(),
                    kind: move_ack_kind_from_gen(m.kind()),
                    reason: move_reject_reason_from_gen(m.reason()),
                    position: model_move_point(m.position()),
                    direction: m.direction(),
                    speed: m.speed(),
                },
            })
        }
        AnyS2c::S2cChat => {
            let m = wrapper
                .msg_as_s2c_chat()
                .ok_or_else(|| anyhow!("missing S2cChat"))?;
            if m.item_receipt() {
                return Ok(S2cMsg::ItemReceived {
                    text: m.text().unwrap_or("").to_string(),
                });
            }
            if let Some(kind) = system_kind_from_gen(m.system_kind()) {
                return Ok(S2cMsg::SystemLine {
                    kind,
                    text: m.text().unwrap_or("").to_string(),
                });
            }
            let channel = m.channel().0;
            let from = m.from().unwrap_or("").to_string();
            let to = m.to().unwrap_or("").to_string();
            let text = m.text().unwrap_or("").to_string();
            Ok(match m.shown().and_then(model_item_slot) {
                Some(item) => S2cMsg::ChatShown { channel, from, to, text, item: Box::new(item) },
                None => S2cMsg::Chat { channel, from, to, text },
            })
        }
        AnyS2c::S2cLevelUp => {
            let m = wrapper
                .msg_as_s2c_level_up()
                .ok_or_else(|| anyhow!("missing S2cLevelUp"))?;
            Ok(S2cMsg::LevelUp {
                level: m.level(),
                base_pts: m.base_pts(),
            })
        }
        AnyS2c::S2cNpcDied => {
            let m = wrapper
                .msg_as_s2c_npc_died()
                .ok_or_else(|| anyhow!("missing S2cNpcDied"))?;
            let drops = m
                .drops()
                .map(|v| v.iter().map(|s| s.to_string()).collect())
                .unwrap_or_default();
            Ok(S2cMsg::NpcDied {
                id: m.id().unwrap_or("").to_string(),
                name: m.name().unwrap_or("").to_string(),
                drops,
                life_before_death: m.life_before_death(),
            })
        }
        AnyS2c::S2cKick => {
            let m = wrapper
                .msg_as_s2c_kick()
                .ok_or_else(|| anyhow!("missing S2cKick"))?;
            Ok(S2cMsg::Kick {
                reason: m.reason().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cNpcUpdate => {
            let m = wrapper
                .msg_as_s2c_npc_update()
                .ok_or_else(|| anyhow!("missing S2cNpcUpdate"))?;
            Ok(S2cMsg::NpcUpdate {
                id: m.id().unwrap_or("").to_string(),
                hp: m.hp(),
            })
        }
        AnyS2c::S2cNpcSpawned => {
            let m = wrapper
                .msg_as_s2c_npc_spawned()
                .ok_or_else(|| anyhow!("missing S2cNpcSpawned"))?;
            let npc = m
                .npc()
                .map(model_npc_view)
                .ok_or_else(|| anyhow!("S2cNpcSpawned has no NPC"))?;
            Ok(S2cMsg::NpcSpawned { npc })
        }
        AnyS2c::S2cNpcVisibility => {
            let m = wrapper
                .msg_as_s2c_npc_visibility()
                .ok_or_else(|| anyhow!("missing S2cNpcVisibility"))?;
            let npcs = m
                .npcs()
                .map(|v| v.iter().map(model_npc_view).collect())
                .unwrap_or_default();
            let items = m
                .items()
                .map(|v| v.iter().map(model_floor_item).collect())
                .unwrap_or_default();
            Ok(S2cMsg::NpcVisibility {
                map_id: m.map_id().unwrap_or("").to_string(),
                origin_x: m.origin_x(),
                origin_y: m.origin_y(),
                npcs,
                items,
            })
        }
        AnyS2c::S2cNpcChanged => {
            let m = wrapper
                .msg_as_s2c_npc_changed()
                .ok_or_else(|| anyhow!("missing S2cNpcChanged"))?;
            let npc = m
                .npc()
                .map(model_npc_view)
                .ok_or_else(|| anyhow!("S2cNpcChanged has no NPC"))?;
            Ok(S2cMsg::NpcChanged { npc })
        }
        AnyS2c::S2cNpcDespawned => {
            let m = wrapper
                .msg_as_s2c_npc_despawned()
                .ok_or_else(|| anyhow!("missing S2cNpcDespawned"))?;
            Ok(S2cMsg::NpcDespawned {
                id: m.id().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cPlayerRun => {
            let m = wrapper
                .msg_as_s2c_player_run()
                .ok_or_else(|| anyhow!("missing S2cPlayerRun"))?;
            Ok(S2cMsg::PlayerRun {
                id: m.id().unwrap_or("").to_string(),
                x: m.x(),
                y: m.y(),
                dest_x: m.dest_x(),
                dest_y: m.dest_y(),
                speed: m.speed(),
            })
        }
        AnyS2c::S2cPlayerJump => crate::jump::decode_s2c(wrapper),
        AnyS2c::S2cStageCleared => crate::stage_clear::decode_s2c(wrapper),
        AnyS2c::S2cPlayerStand => {
            let m = wrapper
                .msg_as_s2c_player_stand()
                .ok_or_else(|| anyhow!("missing S2cPlayerStand"))?;
            Ok(S2cMsg::PlayerStand {
                id: m.id().unwrap_or("").to_string(),
                x: m.x(),
                y: m.y(),
                direction: m.direction(),
                appearance_action: m.appearance_action(),
                contact_name: m.contact_name().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cEntityMovement => {
            let m = wrapper
                .msg_as_s2c_entity_movement()
                .ok_or_else(|| anyhow!("missing S2cEntityMovement"))?;
            Ok(S2cMsg::EntityMovement {
                movement: ModelEntityMovement {
                    entity_id: m.entity_id().unwrap_or("").to_string(),
                    map_id: m.map_id().unwrap_or("").to_string(),
                    server_move_seq: m.server_move_seq(),
                    server_time_ms: m.server_time_ms(),
                    kind: entity_move_kind_from_gen(m.kind()),
                    from: model_move_point(m.from()),
                    to: model_move_point(m.to()),
                    speed: m.speed(),
                    direction: m.direction(),
                    mounted: m.mounted(),
                },
            })
        }
        AnyS2c::S2cActorMotionPlan => {
            let message = wrapper
                .msg_as_s2c_actor_motion_plan()
                .ok_or_else(|| anyhow!("missing S2cActorMotionPlan"))?;
            let plan = message
                .plan()
                .ok_or_else(|| anyhow!("missing ActorMotionPlan"))?;
            Ok(S2cMsg::ActorMotionPlan {
                plan: crate::models::ActorMotionPlan {
                    movement_id: plan.movement_id(),
                    actor_id: plan.actor_id().unwrap_or("").to_string(),
                    map_id: plan.map_id().unwrap_or("").to_string(),
                    server_started_at_ms: plan.server_started_at_ms(),
                    from: model_move_point(plan.from()),
                    waypoints: plan
                        .waypoints()
                        .map(|points| {
                            points
                                .iter()
                                .map(|point| model_move_point(Some(point)))
                                .collect()
                        })
                        .unwrap_or_default(),
                    speed: plan.speed(),
                    direction: plan.direction(),
                    mounted: plan.mounted(),
                    source: match plan.source() {
                        assistant_gen::MotionPlanSource::Assistant => {
                            crate::models::MotionPlanSource::Assistant
                        }
                        assistant_gen::MotionPlanSource::Scripted => {
                            crate::models::MotionPlanSource::Scripted
                        }
                        _ => crate::models::MotionPlanSource::Manual,
                    },
                    run_id: plan.run_id(),
                    assistant_runtime_revision: plan.assistant_runtime_revision(),
                    requested_destination: plan.requested_destination().map(|point| {
                        ModelMovePoint {
                            x: point.x(),
                            y: point.y(),
                        }
                    }),
                },
            })
        }
        AnyS2c::S2cActorRunReaffirmed => {
            let message = wrapper
                .msg_as_s2c_actor_run_reaffirmed()
                .ok_or_else(|| anyhow!("missing S2cActorRunReaffirmed"))?;
            Ok(S2cMsg::ActorRunReaffirmed {
                reaffirmed: crate::models::ActorRunReaffirmed {
                    movement_id: message.movement_id(),
                    reaffirm_seq: message.reaffirm_seq(),
                    actor_id: message.actor_id().unwrap_or("").to_string(),
                    map_id: message.map_id().unwrap_or("").to_string(),
                    server_time_ms: message.server_time_ms(),
                    position: model_move_point(message.position()),
                    destination: model_move_point(message.destination()),
                    speed: message.speed(),
                    run_id: message.run_id(),
                    assistant_runtime_revision: message.assistant_runtime_revision(),
                },
            })
        }
        AnyS2c::S2cActorMotionStopped => {
            let message = wrapper
                .msg_as_s2c_actor_motion_stopped()
                .ok_or_else(|| anyhow!("missing S2cActorMotionStopped"))?;
            Ok(S2cMsg::ActorMotionStopped {
                movement_id: message.movement_id(),
                actor_id: message.actor_id().unwrap_or("").to_string(),
                map_id: message.map_id().unwrap_or("").to_string(),
                server_time_ms: message.server_time_ms(),
                position: model_move_point(message.position()),
                direction: message.direction(),
                reason: motion_stop_reason_from_gen(message.reason()),
            })
        }
        AnyS2c::S2cPlayerSit => {
            let m = wrapper
                .msg_as_s2c_player_sit()
                .ok_or_else(|| anyhow!("missing S2cPlayerSit"))?;
            Ok(S2cMsg::PlayerSit {
                id: m.id().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cActionResult => {
            let m = wrapper
                .msg_as_s2c_action_result()
                .ok_or_else(|| anyhow!("missing S2cActionResult"))?;
            Ok(S2cMsg::ActionResult {
                kind: ModelActionKind::from_u8(m.kind().0),
                result: ModelActionResultKind::from_u8(m.result().0),
                actor_id: m.actor_id().unwrap_or("").to_string(),
                target_id: m.target_id().unwrap_or("").to_string(),
                ability: m.ability().unwrap_or("").to_string(),
                actor_x: m.actor_x(),
                actor_y: m.actor_y(),
                target_x: m.target_x(),
                target_y: m.target_y(),
                direction: m.direction(),
                damage: m.damage(),
                target_life: m.target_life(),
                target_life_max: m.target_life_max(),
                critical: m.critical(),
                item_name: m.item_name().unwrap_or("").to_string(),
                quantity: m.quantity(),
                map_id: m.map_id().unwrap_or("").to_string(),
                reason: m.reason().unwrap_or("").to_string(),
                skill_id: m.skill_id().unwrap_or("").to_string(),
                client_action_id: m.client_action_id(),
            })
        }
        AnyS2c::S2cSkillPresentation => {
            let m = wrapper
                .msg_as_s2c_skill_presentation()
                .ok_or_else(|| anyhow!("missing S2cSkillPresentation"))?;
            Ok(S2cMsg::SkillPresentation {
                kind: ModelSkillPresentationKind::from_u8(m.kind().0),
                cast_id: m.cast_id().unwrap_or("").to_string(),
                geometry_seed: m.geometry_seed().unwrap_or("").to_string(),
                actor_id: m.actor_id().unwrap_or("").to_string(),
                target_id: m.target_id().unwrap_or("").to_string(),
                skill_id: m.skill_id().unwrap_or("").to_string(),
                level: m.level(),
                actor_x: m.actor_x(),
                actor_y: m.actor_y(),
                target_x: m.target_x(),
                target_y: m.target_y(),
                direction: m.direction(),
                geometry_phase: m.geometry_phase(),
                retire_x: m.retire_x(),
                retire_y: m.retire_y(),
                explode: m.explode(),
                map_id: m.map_id().unwrap_or("").to_string(),
                timer_carry: m.timer_carry(),
                duration_ms: m.duration_ms(),
            })
        }
        AnyS2c::S2cScreenFade => {
            let m = wrapper
                .msg_as_s2c_screen_fade()
                .ok_or_else(|| anyhow!("missing S2cScreenFade"))?;
            Ok(S2cMsg::ScreenFade {
                interaction_id: m.interaction_id().unwrap_or("").to_string(),
                fade_id: m.fade_id().unwrap_or("").to_string(),
                sequence: m.sequence().unwrap_or("").to_string(),
                from_level: m.from_level(),
                target_level: m.target_level(),
                step_ms: m.step_ms(),
                first_step_immediate: m.first_step_immediate(),
                requires_completion: m.requires_completion(),
            })
        }
        AnyS2c::S2cMapPresentation => {
            let m = wrapper
                .msg_as_s2c_map_presentation()
                .ok_or_else(|| anyhow!("missing S2cMapPresentation"))?;
            Ok(S2cMsg::MapPresentation {
                event_id: m.event_id().unwrap_or("").to_string(),
                map_id: m.map_id().unwrap_or("").to_string(),
                kind: ModelMapPresentationKind::from_u8(m.kind().0),
                definition_id: m.definition_id().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cVisibleTaskLogDeleted => {
            let m = wrapper
                .msg_as_s2c_visible_task_log_deleted()
                .ok_or_else(|| anyhow!("missing S2cVisibleTaskLogDeleted"))?;
            Ok(S2cMsg::VisibleTaskLogDeleted {
                event_id: m.event_id().unwrap_or("").to_string(),
                task_id: m.task_id().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cTaskPanel => {
            let message = wrapper
                .msg_as_s2c_task_panel()
                .ok_or_else(|| anyhow!("missing S2cTaskPanel"))?;
            Ok(S2cMsg::TaskPanel {
                kind: ModelTaskPanelKind::from_u8(message.kind().0),
                value: message.value().unwrap_or("").to_string(),
                npc_id: message.npc_id().unwrap_or("").to_string(),
            })
        }
        AnyS2c::S2cPlayerRenamed => {
            let m = wrapper
                .msg_as_s2c_player_renamed()
                .ok_or_else(|| anyhow!("missing S2cPlayerRenamed"))?;
            Ok(S2cMsg::PlayerRenamed {
                old_name: m.old_name().unwrap_or("").to_string(),
                new_name: m.new_name().unwrap_or("").to_string(),
                self_renamed: m.self_renamed(),
            })
        }
        AnyS2c::S2cFloorItem => {
            let m = wrapper
                .msg_as_s2c_floor_item()
                .ok_or_else(|| anyhow!("missing S2cFloorItem"))?;
            let item = m
                .item()
                .map(model_floor_item)
                .unwrap_or_else(|| ModelFloorItem {
                    id: String::new(),
                    name: String::new(),
                    x: 0,
                    y: 0,
                    owner: String::new(),
                    item: ModelItemSlot::default(),
                });
            Ok(S2cMsg::FloorItem {
                item,
                appeared: m.appeared(),
            })
        }
        AnyS2c::S2cAttrUpdate => {
            let m = wrapper
                .msg_as_s2c_attr_update()
                .ok_or_else(|| anyhow!("missing S2cAttrUpdate"))?;
            Ok(S2cMsg::AttrUpdate {
                strength: m.strength(),
                celerity: m.celerity(),
                body: m.body(),
                soul: m.soul(),
                base_pts: m.base_pts(),
                phys_atk: m.phys_atk(),
                magic_atk: m.magic_atk(),
                phys_def: m.phys_def(),
                accuracy: m.accuracy(),
                dodge: m.dodge(),
                life_max: m.life_max(),
                mana_max: m.mana_max(),
                thew_max: m.thew_max(),
                magic_def: m.magic_def(),
                fight_pts: m.fight_pts(),
                live_pts: m.live_pts(),
                numen: m.numen(),
                pk: m.pk(),
                fame: m.fame(),
                honor: m.honor(),
                rank: m.rank(),
                flower: m.flower().unwrap_or("").to_string(),
                married: m.married(),
                partner: m.partner().unwrap_or("").to_string(),
                favor: m.favor(),
                master: m.master().unwrap_or("").to_string(),
                prentice: m.prentice().unwrap_or("").to_string(),
                attack_wu_xing: RustWuXing::from_u8(m.attack_wu_xing().0),
                defend_wu_xing: RustWuXing::from_u8(m.defend_wu_xing().0),
                fire_atk: m.fire_atk(),
                lightning_atk: m.lightning_atk(),
                ice_atk: m.ice_atk(),
                poison_atk: m.poison_atk(),
                fire_def: m.fire_def(),
                lightning_def: m.lightning_def(),
                ice_def: m.ice_def(),
                poison_def: m.poison_def(),
            })
        }
        AnyS2c::S2cInventory => {
            let m = wrapper
                .msg_as_s2c_inventory()
                .ok_or_else(|| anyhow!("missing S2cInventory"))?;
            if m.changes().is_some() || m.revision() != 0 {
                return Err(anyhow!("inventory patch requires a connection baseline"));
            }
            let inventory = model_inventory(
                m.inventory().ok_or_else(|| anyhow!("missing inventory baseline"))?,
            );
            Ok(S2cMsg::Inventory {
                inv: inventory,
                gold: m.gold(),
                store_gold: m.store_gold(),
                item_gold: m.item_gold(),
                cloth_appearance: m.cloth_appearance(),
                weapon_appearance: m.weapon_appearance(),
                cloth_class_override: m.cloth_class_override(),
                weapon_class_override: m.weapon_class_override(),
                aura_tint: m.aura_tint(),
            })
        }
        AnyS2c::S2cEquipmentUpgradePreview | AnyS2c::S2cEquipmentUpgradeResult => {
            crate::equipment_upgrade::decode_s2c(wrapper)
        }
        AnyS2c::S2cEquipmentRefineState => crate::equipment_refine::decode_s2c(wrapper),
        AnyS2c::S2cEquipmentInlayState => crate::equipment_inlay::decode_s2c(wrapper),
        AnyS2c::S2cEquipmentRecycleState => crate::equipment_recycle::decode_s2c(wrapper),
        AnyS2c::S2cMountAppearance => {
            let update = wrapper
                .msg_as_s2c_mount_appearance()
                .ok_or_else(|| anyhow!("missing S2cMountAppearance"))?;
            Ok(S2cMsg::MountAppearance {
                sprite: update.sprite().map(crate::mount_appearance::decode),
            })
        }
        AnyS2c::S2cSkillList => {
            let m = wrapper
                .msg_as_s2c_skill_list()
                .ok_or_else(|| anyhow!("missing S2cSkillList"))?;
            let skills = m
                .skills()
                .map(|values| {
                    values
                        .iter()
                        .map(|skill| ModelSkillEntry {
                            skill_id: skill.skill_id().unwrap_or("").to_string(),
                            name: skill.name().unwrap_or("").to_string(),
                            level: skill.level(),
                            exp: skill.exp(),
                            cooldown_ticks: skill.cooldown_ticks(),
                        })
                        .collect()
                })
                .unwrap_or_default();
            let quick_skill_ids = m
                .quick_skill_ids()
                .map(|values| values.iter().map(str::to_string).collect())
                .unwrap_or_default();
            Ok(S2cMsg::SkillList {
                skills,
                quick_skill_ids,
            })
        }
        _ => unreachable!("dispatched by s2c_decode::decode_s2c"),
    }
}
