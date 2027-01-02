# 移动、传送和打造材料验收

## 这次要验证什么

按玩家的操作顺序检查能否走出去、传送后能否继续操作、材料是否少占格和旧物品能否继续使用。只使用本地隔离角色、公开地图碰撞数据和临时存档。地图样本能证明特定路线存在风险，不能据此认定某次现场卡位的原因。

| 改动 | 允许发生的变化 | 必须守住的边界 |
| --- | --- | --- |
| 移动预测 | 达到预测上限后等待 25 个 40 毫秒的逻辑步，自动补发一次跑步和位置。之后首次改道立即补报，连续改道合并 | 普通客户端和极简网页共用预测上限 `220 × max(1, 速度 / 4)` 像素。服务端仍校验位置，无新操作不循环重发 |
| 跳跃与寻路 | 点击位置和最后一帧实际落点都要合法。落点至少有一个可步行邻格 | 可以从孤立格跳出。沿途能越过低障碍，不能穿墙。跳跃不提供无敌 |
| 下坐骑、随机落点及重登 | 以 24 个连通格为安全区门槛，避免下马后或随机传送后无路可走 | 24 格门槛不用于手动跳跃和定点位移。NPC 刷新沿用原规则 |
| 同图位移 | 位移成功发 MoveAck Resync，按新位置重建本地预测，丢弃旧路线，桌面小地图回中 | 正常 MoveResult 确认不拉回角色，旧地图 Resync 不能覆盖当前地图。普通更新不打断拖图 |
| 打造材料 | 只对新产出种类 10 的品质做映射。原 0、1、2、3、4 分别对应 0、2、2、2、4 | 凡器、法器等类别仍单独计算。旧品不批量转换。名称、类别、品质、认主、到期日、数量上限都影响合堆 |
| 精炼 | 保持原来跨级所需总数量。只消费完成整组的数量 | 余料保留原品质。旧中品、精品能继续用。宝石不跳级。当前规则仍关闭永久炼化 |

## 验收范围

- US01 至 US04 检查能否从卡位恢复、从孤岛脱困以及传送后继续行动。复现时分别记录服务端确认位置、客户端预测位置和画面显示位置，区分网络停顿、地形限制和显示滞后。
- US05 至 US07 检查[材料产出、堆叠与精炼](../guide/gathering.md)。使用同名、同类、同认主、同到期日且数量不超上限的五种原品质做对照。全新产出应占三堆，已有五堆旧货不能自动减少。
- US08 是工作区已有功能的联动回归，包括 1000 格背包和 2000 格仓库。这里同时列出新增测试与复用测试，单个用例通过只证明该项断言成立。

## 用户故事与使用场景

| 故事 | 玩家目标 | 场景 | 前置条件及操作 | 完成标准 |
| --- | --- | --- | --- | --- |
| US01 | 作为跑图玩家，我希望短暂卡住后继续赶路 | UC01 | 发起长距离移动，在服务端站定后继续走，再恢复位置确认 | 不靠跳跃或重登就能到达目的地 |
| US01 | 网络持续异常时，我希望点停或改道仍有效 | UC02 | 丢失重试回复，重新点击、停止、延迟回复或拒绝 | 不刷包、不瞬移，旧路线不能复活 |
| US02 | 作为步行玩家，我要安全跳过水面 | UC03 | 点击对岸、贴岸、墙后和孤立格，尝试反向跳出 | 服务端、预测和寻路对落点的判断一致 |
| US02 | 跳跃被打断时，我希望重回可站立的位置 | UC04 | 在空中被纠正、超时、存档或切到后台 | 水面上的中途位置不会成为永久站位 |
| US03 | 骑乘和传送时，我希望落地后能走 | UC05 | 在水面、小岛和开阔地上下坐骑、受击、随机传送、重登 | 不困在孤岛，不误移正常站位 |
| US04 | 作为施法玩家，我希望画面跟着角色走 | UC06 | 移行幻影、随机位移、传送门、同图回原点、旧图延迟回包 | 位置、路径起点和可见对象随有效位移更新 |
| US04 | 作为看图找怪的玩家，我希望传送后仍能辨认目标 | UC07 | 拖动小地图后传送，再选择目标 | 角色回到图中心，正确显示附近对象、敌我颜色和有效目标 |
| US05 | 作为采集和挂机玩家，我希望不同来源的同类材料尽量合堆 | UC08 | 采集、挖矿、剥取、掉落、单件和批量分解 | 每个类别只新出下品、上品、极品，其他物品品质不变 |
| US06 | 作为有旧库存的玩家，我希望原材料价值保持不变 | UC09 | 新旧混装、跨页存取、重登、打造和满包拾取 | 同条件才合并，不丢不串，不强制整理，满包光标行为保留 |
| US07 | 作为工坊玩家，我希望明确知道能合几份 | UC10 | 精炼普通和旧材料，覆盖数量不足、正好、余料和满栏 | 成品与余料可取回，失败时不扣料，保留类别和绑定 |
| US08 | 作为从旧版本回来的玩家，我希望其他操作不受影响 | UC11 | 大背包、仓库、交易、摆摊、丢弃、聊天、挂机技能、地图指南 | 经济操作保持原子性，界面不操作过期对象，其他玩法可继续使用 |

## 自动化验收用例

每行的最后一列是可直接检索的 Rust 测试名。同一行列出多个测试时必须全部通过。测试名用于定位实现，具体操作和预期以中间两列为准。

| 编号 | 场景 | 准备和操作 | 可观察结果 | 测试名 |
| --- | --- | --- | --- | --- |
| TC01 | UC01 | 让服务端站定，先发位置，再发 Run 和新位置 | 站定时忽略位置，Run 本身不移动，重试后确认位置 | `a_held_client_can_resume_after_the_server_stood_without_a_jump` |
| TC02 | UC01 | 临时 SQLite 启动真实服务端，二进制 WebSocket 依次发 Run、Stand、旧位置和恢复请求 | 依次确认偏移 216、240，无旧位置应答，无跳跃 | `held_walk_recovers_over_websocket_without_a_jump` |
| TC03 | UC01 | 客户端连续推进 900 帧，第二次 Run 后恢复确认 | 只发两次 Run，预测和确认均到终点 | `an_interrupted_run_recovers_at_the_leash_without_a_jump` |
| TC04 | UC01 | 极简网页导航缺确认 6 秒，再确认重试点 | 只有一对 Run 和 Move，恢复后到终点 | `a_stalled_route_reasserts_run_and_position_once_until_confirmed` |
| TC05 | UC02 | 全程不回位置，经过 24、25 个逻辑步以及一次跨多步的停顿 | 不越界，过阈值只触发一次，计数饱和不回绕 | `held_retry_is_edge_triggered_across_slow_frames_and_very_long_stalls` `the_run_holds_at_the_confirmation_leash_without_checkpoint_acks` |
| TC06 | UC02 | 自动重试无回复再点两次 | 立即只补一条位置，后续改道合并等待，确认坐标不自增 | `clicking_after_a_lost_retry_reports_the_held_point_only_once` |
| TC07 | UC02 | 拒绝位置后延迟返回旧寻路结果 | 回到服务端位置，只站定一次，旧请求被忽略 | `a_rejected_checkpoint_snaps_back_and_stands_once` `a_stale_reply_is_ignored` |
| TC08 | UC03 | 31 张地图各取一条步行不通、骑乘可通的路线，先点岸边，再用安全瞄准点 | 19 条直接通过，12 条拒绝危险落点，31 条安全瞄准均落到预定岸格 | `island_routes_reject_water_and_can_still_reach_the_original_bank` `server_validates_the_same_island_routes_as_client_prediction` |
| TC09 | UC03 | 从 (320,320) 点 (640,320)，只把真实落点 (600,320) 设为水面 | 起跳前拒绝，跳过低障碍落到开阔地仍可行 | `jump_checks_the_last_flight_frame_and_allows_escape_from_an_island` `jump_checks_actual_landing_but_allows_leaving_an_isolated_cell` |
| TC10 | UC03 | 自动寻路从孤岛到岸，再反向规划 | 允许离岛，不能把孤岛当落脚点 | `automatic_jumps_can_leave_an_isolated_cell_but_never_aim_to_land_on_it` |
| TC11 | UC03 | 中途有墙、冷却中、骑乘、定身、眩晕、忙碌、体力不足、零距离或超距 | 保留起跳限制及体力提示 | `every_source_refusal_is_reported_in_do_jump_order` `a_wall_on_the_path_refuses_the_jump` `low_stamina_refusal_uses_the_source_text` |
| TC12 | UC03 | 怪物法术结算前跳到射程内或射程外 | 射程内仍受伤，射程外避开该次攻击 | `jumping_inside_the_skill_range_still_takes_a_queued_magic_hit` `jumping_beyond_the_skill_range_avoids_a_queued_magic_hit` |
| TC13 | UC04 | 丢失落地包，在水上超时；另一次正常落地 | 前者纠正到起点，后者不被回拉 | `a_lost_landing_checkpoint_cannot_leave_the_jumper_on_water` `a_landed_flight_ends_without_a_correction` |
| TC14 | UC04 | 跳过水面过程中取断开连接的存档镜像 | 镜像从安全起点恢复，在线角色仍能落在对岸 | `saving_mid_jump_does_not_strand_the_player_or_interrupt_the_live_flight` |
| TC15 | UC04 | 迟到、飞出轨迹、超过终点及正常慢帧 | 异常包回滚，合法慢帧仍可落地 | `a_late_checkpoint_is_rolled_back` `a_checkpoint_past_the_landing_point_is_rolled_back` `an_off_line_checkpoint_stands_the_jumper_and_broadcasts_it` `a_checkpoint_delayed_by_a_slow_frame_still_lands` |
| TC16 | UC05 | 把岸分成 1、2、23、24、25 格连通区，另放不连通的陆地 | 只计算当前连通区，24 格起可以下坐骑 | `dismount_requires_twenty_four_connected_cells_not_disconnected_dry_land` |
| TC17 | UC05 | 使用相同的受击掷骰，在开阔地和孤岛触发落马 | 保持原概率，孤岛上不会被迫落马 | `a_rider_losing_life_is_knocked_off_on_a_one_in_five_roll` |
| TC18 | UC05 | 随机选点包含孤立陆地，另让骑乘中的角色穿过传送门 | 随机落点跳过封闭格，过门后站定，可手动下马 | `random_player_landings_skip_sealed_walkable_cells` `portal_crossed_while_mounted_running_lands_standing_and_q_dismounts` |
| TC19 | UC05 | 重登时分别被角色和怪物围住、地形封闭且回退点也不可走 | 临时围堵不搬人，地形封闭时修复到可走位置 | `a_player_ringed_by_standing_players_and_a_monster_is_not_relocated` `the_blocked_fallback_is_repaired_to_a_point_the_player_can_walk_from` |
| TC20 | UC06 | 施放位移技能，检查孤岛与合法岸格，再实际释放一级移行幻影 | 跳过孤岛，从 (520,322) 落到 (544,336)，收到位置纠正 | `skill_movement_skips_islands_and_sends_a_placement_on_land` `a_successful_blink_releases_a_resync_at_the_snapped_destination` |
| TC21 | UC06 | 解码带长度的位移回包，换图后再收到旧图回包 | 仅本图更新自己及预测坐标，旧图无效 | `a_skill_placement_moves_the_owner_but_never_back_to_a_previous_map` `skill_resync_replaces_prediction_only_on_its_own_map` |
| TC22 | UC06 | 积压寻路时同图传送，分别收到旧快照和回到起点的明确纠正 | 旧快照不回拉，明确纠正生效，取消积压路线和重试 | `same_map_teleport_discards_an_old_queued_route_and_stall` `a_stale_world_placement_does_not_undo_an_accepted_walk` `an_explicit_placement_back_to_the_walk_start_is_adopted` |
| TC23 | UC06 | 经过传送区，在同图刷新视野 | 站定后传送，已隐藏的物品不会重新出现 | `accepted_checkpoint_inside_a_transition_trap_stands_and_teleports` `same_map_skill_relocation_refresh_keeps_a_failed_route_item_hidden` |
| TC24 | UC07 | 拖动桌面小地图后先正常移动、再同图传送 | 只有明确传送才回中 | `same_map_teleport_recenters_a_panned_minimap_only_on_placement` |
| TC25 | UC07 | 查看不同动作、死亡状态及队伍筛选下的小地图 | NPC 按动作着色，死亡不显示，队友紫色，队伍模式只显示队友 | `npc_points_follow_original_action_colors` `minimap_skips_npcs_in_the_source_die_state` `minimap_uses_purple_for_teammates_and_filters_state_two_to_teammates_only` |
| TC26 | UC07 | 目标存活时刷新，再让它消失 | 前者保留待攻击目标，后者清除 | `pending_attack_survives_while_the_monster_lives` `pending_attack_is_dropped_when_the_monster_vanishes` |
| TC27 | UC08 | 遍历五类材料各五个原品质，对照食物及其他种类 | 材料类别保留，品质按三档映射，食物沿用原规则 | `only_new_materials_use_three_qualities_in_each_class` `gathered_food_drops_its_rolled_quality` |
| TC28 | UC08 | 手动分解、批量分解并开启自动回收 | 材料类别不串，使用相同三档规则，自动回收只处理开启后收到的匹配装备 | `manual_decomposition_uses_the_same_three_material_qualities` `batch_decomposition_keeps_class_and_groups_material_quality` `auto_recycle_takes_only_matching_equipment_received_after_enabling` |
| TC29 | UC08 | 改变角色等级，生活技能刚达标、差一级或未学，再测剥取目标 | 采集看生活技能，不限制角色等级，未学或技能等级不足不能剥取 | `production_gathering_accepts_exact_character_and_skill_level_boundary` `production_gathering_rejects_life_skill_one_level_below_boundary` `production_gathering_rejects_unlearned_life_skill` `production_gathering_ignores_the_character_level` `source_corpse_with_unlearned_or_underlevel_skill_is_not_a_skin_target` |
| TC30 | UC09 | 五类乘五品质的 25 个库存样本两两尝试合堆，再改变认主、期限和栈上限 | 625 组配对仅允许同类同品质，其他限制仍生效 | `material_merge_matrix_keeps_class_grade_binding_expiry_and_stack_limit` |
| TC31 | UC09 | 生成 25 种旧品，混入新产物，连续读写 SQLite 并重登 | 测试角色也保留原类和品质，旧堆不被转换，新产物只与兼容堆合并 | `material_fixtures_preserve_legacy_grades_in_every_class` `materials_keep_legacy_grades_and_merge_new_rolls_across_relogin` |
| TC32 | UC09 | 用工坊内的材料打造，另测满包接收、包和光标均满 | 打造按材料品质和进度计算，失败不半合并、不丢物，保留光标及待拾取行为 | `equipment_recipe_uses_craft_container_quality_and_progress` `full_bag_rejects_without_partial_merge_or_loss` `source_receive_preserves_the_hidden_pick_list_when_bag_and_cursor_are_full` |
| TC33 | UC10 | 分别用 15 下品、5 旧中品、72 上品、9 旧精品，以及各少一份的材料和两颗下品宝石 | 前两组升上品，后两组升极品，少一份不扣，宝石只升一级 | `material_epuration_preserves_step_costs_legacy_stacks_and_gem_rules` |
| TC34 | UC10 | 用 32 份下品精炼，再让工坊没有空位放余料 | 得两份上品、余两份原料，绑定保留，无空间时不损耗 | `epuration_preserves_source_quotient_remainder_and_binding` `full_craft_box_cannot_destroy_leftover_materials` |
| TC35 | UC10 | 单独测可选炼化规则的跨级报价，再用正常规则批量打造并重启 | 可选分支报价和实扣一致，不对玩家开放新入口，正常工坊状态可恢复 | `optional_material_refinement_quotes_and_charges_all_crossed_steps` `production_crafting_batch_lifecycle_survives_restart` |
| TC36 | UC11 | 批量存取到末格，重放、替换后重试，重启再查 | 仓库 2000 格可用，旧选择不能操作新堆，失败不部分提交 | `warehouse_batch_is_atomic_and_uses_all_2000_slots` `warehouse_batch_merges_stacks_and_rejects_stale_or_replayed_picks` `negotiated_warehouse_move_and_batch_are_atomic` `warehouse_batch_survives_restart` |
| TC37 | UC11 | 经协议往返高位格号、仓库选择和确认字段 | 背包第 1000 格、仓库高位格号及校验信息完整 | `bag_commands_keep_the_full_slot_number_through_the_wire` `guarded_warehouse_selection_preserves_slot_and_all_guard_bits` |
| TC38 | UC11 | 执行物品操作和双人交易后重启 | 数量及所有权正确，交易原子提交 | `production_inventory_operations_survive_restart` `production_direct_trade_is_atomic_and_survives_storage_recovery` |
| TC39 | UC11 | 分别靠近跟随宠物、城镇 NPC 和玩家摆摊 | 宠物和 NPC 不阻挡，玩家间距限制保留 | `a_following_pet_does_not_block_a_stall` `a_town_npc_does_not_block_a_stall` `a_nearby_player_still_blocks_an_unlicensed_stall` |
| TC40 | UC11 | 开始丢弃或销毁后替换物品，再确认或等计时结束 | 确认绑定原堆，操作前重新校验 | `a_replaced_stack_cannot_be_discarded_with_a_previous_confirmation` `destroy_rechecks_the_only_stack_when_the_timer_finishes` `menu_and_life_skill_destroy_echo_the_confirmation_guard` |
| TC41 | UC11 | 100 个其他在线角色，申请连续用药 9999 次；另测空包、末格、旧顺序和重复标识 | 每批上限 200 次，原性能门槛 150 毫秒内，遍历顺序不变 | `the_largest_batch_is_a_short_turn` `sparse_traversal_preserves_visual_fallback_and_duplicate_id_order` |
| TC42 | UC11 | 聊天切频道，再检查侧栏和原始索引 | 先过滤再合并，历史及索引保留 | `side_feed_filters_before_merging_and_preserves_history` `chat_summary_keeps_every_raw_index_and_filters_by_kind` |
| TC43 | UC11 | 静止目标前释放后期技能并检查资源 | 能造成伤害，资源消耗仍受约束 | `late_spells_damage_stationary_targets_and_respect_resource_costs` |
| TC44 | UC11 | 读取服务端传送列表并提交地图键，再用受限、过期或损坏的指南 | 提交原地图键，异常指南不能触发传送 | `restricted_stale_or_corrupt_guide_cannot_trigger_a_teleport` `land_scroll_reads_the_server_list_and_sends_the_original_map_key` |
| TC45 | UC02 | 走向远处后点停或切为与 NPC 对话，再让服务端拒绝停止位置 | 清除原终点，改交互先报告停点，拒绝时按确认位置站定 | `stop_stands_and_forgets_the_destination` `an_npc_click_that_supersedes_a_run_reports_the_stop_point_first` `a_rejected_stop_point_snaps_the_standing_prediction_back` |
| TC46 | UC03 | 正常起跳后在三秒内再跳，再尝试骑乘起跳 | 首次扣体力并广播，后两种起跳被拒绝 | `accepted_jump_spends_stamina_broadcasts_and_does_not_teleport` `a_second_jump_inside_three_seconds_is_refused` `mounted_players_cannot_jump` |
| TC47 | UC04 | 在物理伤害进入队列后分别原地等待和跳离 | 前者受伤，后者避开本次伤害 | `standing_still_takes_the_same_queued_physical_hit` `jumping_out_of_a_queued_physical_hit_avoids_its_damage` |
| TC48 | UC09 | 稀疏页存取、调整末页大小、触发顺序修复、读取损坏页 | 未变页继续共享，移除的格不重现，损坏页不能静默通过 | `partial_pages_resize_without_resurrecting_items` `reads_and_order_repairs_leave_unaffected_pages_shared` `sparse_roundtrip_and_corrupt_pages` |
| TC49 | UC11 | 移动、移除物品，改变货币并重建同步基线，操作末格和越界格 | 增量按序应用，高位格保留身份，越界不部分提交 | `ordered_patches_cover_moves_removal_currency_and_rebase` `high_bag_slots_keep_their_identity_and_out_of_range_operations_are_atomic` `split_reaches_the_last_free_slot_and_rejects_a_full_bag` |
| TC50 | UC11 | 开关怪物名称名单，启用空名单、修改名称并重新读取品质选择 | 空名单启用时不匹配，关闭时忽略旧文本，修改名称保留打怪品质 | `enabled_empty_memo_denies_every_target_including_empty_names` `disabled_filter_ignores_a_retained_nonempty_memo` `changing_names_keeps_the_monster_grades` |
| TC51 | UC02 | 丢失自动重试的回复，分别在等待的第 24 至 60 个逻辑步单击一次 | 37 个时点都能恢复，预测和确认位置均到达新终点 | `a_single_click_recovers_at_every_tick_around_the_lost_retry` |
| TC52 | UC02 | 自动重试后连续改道，分别继续等待、停止或收到拒绝 | 首次立即补报，冷却期内的输入合并，仍受阻时在 25 步后只补发最新目的地和当前位置。停止或拒绝清空待发状态 | `input_after_automatic_retry_is_immediate_then_coalesced_until_due` `coalesced_input_uses_the_latest_destination_and_stop_cancels_it` |
| TC53 | UC01 | 快速坐骑在确认延迟时继续移动 | 普通移动和极简导航按相同速度换算预测范围，速度 9 时上限为 495 像素 | `a_fast_mount_uses_the_same_confirmation_distance_in_text_navigation` `a_mount_outruns_a_slow_confirmation_without_holding` |
| TC54 | UC11 | 重复判断怪物回血和攻击技能缺失 | 仅查询不会消耗重测机会或累加缺技能次数 | `previewing_a_healed_monster_does_not_spend_another_measurement` `checking_missing_attacks_does_not_advance_the_callback_count` |
| TC55 | UC11 | 重复检查任务奖励，模拟发奖失败、脚本失败、重复领奖和清除指定记录 | 查询和失败不占领取资格，成功后防重，清除匹配记录后可再次领取 | `source_reward_log_rejects_duplicates_until_matching_del_task_log` `failed_script_rolls_back_the_reward_claim_it_recorded` |
| TC56 | UC11 | 重复检查强化目标，覆盖匹配、已替换和空格 | 背包和装备共享页仍与原快照共享 | `enhancement_check_never_detaches_shared_pages` |
| TC57 | UC11 | 重复判断宠物能否护主，再执行护主 | 判断不消耗机会，执行后进入冷却 | `a_pet_guards_once_and_then_rests` |

## 端到端与人工验收

Rust 用例验证规则和协议。下列交互单独记录结果，测试通过、跳过、环境缺失和未执行分开记。模拟器或宿主机 Godot 不能代替安卓实机，前端单测不能代替浏览器联机。

| 编号 | 场景 | 玩家操作和验收标准 | 自动化入口或复核平台 |
| --- | --- | --- | --- |
| E01 | UC01、UC02 | 手机长按摇杆后反向推动，桌面点远处后反向点地。丢确认后恢复网络，角色不回拉、不重复出发。抓取测试服发包次数 | 移动端 TC-03.1、03.2；桌面、普通网页、安卓、极速网页复核断网部分 |
| E02 | UC03、UC04 | 点跳、长按瞄准、取消，分别在岸边和水上断线重连。能跳回岸，不能踩水或穿墙 | 移动端 TC-22.6、22.8；图形端复核断线，极速网页复核位置 |
| E03 | UC05 | 骑乘过门，另一客户端观察坐骑和落地，受击后继续行走 | 移动端 TC-03；双客户端复核 |
| E04 | UC06、UC07 | 小地图切三种状态、输入坐标、传送、点队友、点 NPC。80%、90%、100% 缩放下按钮不重叠，实际点位与目标一致 | 移动端 TC-22.9 至 22.13、22.16；桌面和普通网页复核拖图，极速网页只查坐标和列表 |
| E05 | UC02 | 三飞 80 级切仇杀并确认，两次登出分别被摇杆、点地取消，第三次静止直到退出 | 移动端 TC-22.15 |
| E06 | UC08 | 采集、挖矿、剥取及单件分解，检查背包中的材料类别和品质 | 移动端 TC-03、TC-08.17；各端复核同一临时角色 |
| E07 | UC09、UC10 | 兔毛 15、铅矿石 72、旧中品孔雀石 5、旧精品铁矿石 9 分别放入工坊，精炼后取回，检查类别不变且各得一份 | 移动端 TC-08.18 的四个参数；各端复核提示、费用和余料 |
| E08 | UC09、UC11 | 在背包和仓库首页、跨页和末格混放新旧材料，存取后换端重登，核对数量、品质、绑定、期限和金币 | 各端人工核对，另见[背包与仓库迁移计划](../bag-1000-migration.md) |
| E09 | UC09、UC11 | 满包时接收物品，观察光标，腾格再接收。另一端尝试使用已经换过物品的旧选择 | 各端核对总量，光标行为只在支持光标的端检查 |
| E10 | UC11 | 新角色开始挂机，分别切换只采集、只拾取、宠物代打和正常战斗，随后打开聊天切换频道 | 四端检查战斗资源、击杀、提示频率、历史和当前频道，不重置旧配置 |

## 复跑

使用本地测试资源和临时数据库。以下为分组入口，核对命中的测试名，零命中不能算通过。客户端、服务端、测试角色生成器及移动端扩展要来自同一版代码。桌面端需要本地字体和图形资源。

```sh
uv run tools/client_features/check.py
uv run tools/test/run.py check
(cd client && cargo test --locked -p xlqy-core -p xlqy-movement -p xlqy-web-facade -p xlqy-wire -p \
  xlqy-app --lib)
(cd client && cargo test --locked -p xlqy-bevy --bin xlqy-bevy -- minimap movement_sync:: \
  hud::location same_map_teleport game_render::input::source_key_tests entity_interaction:: \
  runtime::inbox::placement --test-threads=1)
(cd server && cargo test --locked -p xlqy3-shared --lib)
(cd server && cargo test --locked -p xlqy3-server --test runtime_json_ratchet)
(cd server && RUST_MIN_STACK=16777216 cargo test --locked -p xlqy3-server --lib -- \
  session::jump::tests checkpoint_tests \
  run_speed_tests movement:: passability:: dismount knock_off_mount random_spc_pos gathering:: \
  items::tests crafting::tests recycle_decompose hangzhou_relocation mount_render::tests without_json \
  session::assistant_resource_tests combat_rule_tests materials_keep_legacy v3_rules::tests \
  session::skill_release::tests same_map_skill_relocation_refresh \
  session::lifecycle::statistics_tests inventory::tests:: session::spell_rotation_tests \
  session::trade_lock_tests session::item_batch::tests session::gift_box_tests db::local_sqlite_tests \
  material_fixtures_preserve_legacy_grades assistant::tests::combat_progress default_attack \
  death::tests workshop_remote source_reward_log failed_script_rolls_back_the_reward_claim \
  --test-threads=2)
(cd server && cargo test --locked -p xlqy3-server --features test-world-harness --test \
  checkpoint_production_e2e -- --test-threads=1)
(cd server && cargo test --locked -p xlqy3-server --features test-world-harness --test production_e2e \
  -- --include-ignored --test-threads=2 production_gathering_ inventory_delta:: \
  warehouse_batch_survives_restart vending_proximity:: \
  production_inventory_operations_survive_restart \
  production_crafting_batch_lifecycle_survives_restart \
  production_direct_trade_is_atomic_and_survives_storage_recovery)
(cd web-companion && pnpm exec vitest run --maxWorkers=2)
(cd tools && python3 -m unittest test_check_bag_migration)
(cd site && uv run --python '>=3.11' python -m unittest test_gathering)
```

移动端先准备本地服务端、测试角色生成器、Godot 扩展和客户端资源。将 `XLQY_E2E_ASSETS` 指向完整本地资源目录，否则宿主机跳过城镇 NPC 交互。在 `mobile` 下使用 `XLQY_E2E_HEADLESS=1 pnpm exec vitest run --config vitest.e2e.config.ts test/e2e/03_*ts test/e2e/08_*ts test/e2e/22_*ts` 验证操作。在 macOS 可用 `XLQY_E2E_HEADLESS=draw` 复跑移动与小地图绘制检查。图像、触控尺寸和连续帧需要带完整资源的绘制环境或设备，在设备上另跑 `03`、`08`、`22`，核对未跳过 NPC 交互。连续移动需要 40 次采样均显示角色、移动帧超过 30、冻结占比低于 20%。
