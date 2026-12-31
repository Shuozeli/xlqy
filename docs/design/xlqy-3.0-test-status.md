# XLQY 3.0: what is tested

This page replaces the video checklist (38 of 38 "accepted"), the gameplay
checklist (all "accepted") and the first test audit. Their evidence was videos.
A video shows that a scene opens and moves. It does not show that the rules
behind it are right, and most of the errors in
[xlqy-3.0-fix-list.md](xlqy-3.0-fix-list.md) were found in cases marked as
accepted. The scripts and the videos were never part of the repository either,
so nobody could repeat them.

The rule now: **a case counts as tested only when an automatic test names it.**
Every test in the table exists; `tools/tests/test_v3_test_status.py` checks
that. "Partly" says what is missing.

## Cases

| Case | Tested | Tests |
|---|---|---|
| Delete a character | yes | `another_accounts_character_cannot_be_deleted`, `local_sqlite_soft_delete_hides_the_character_and_keeps_its_name_reserved` |
| Come back after a lost connection | yes | `the_reconnect_logs_in_with_the_token`, `an_expired_token_ends_the_reconnect_on_the_login_screen` |
| Start: 10万 钱, no 元宝, starter pack | yes | `v3_starter_money_is_100k_with_zero_yuanbao`, `v3_starter_pack_grants_lv50_starter_set_and_starter_mount_for_all_professions_and_genders`, `v3_starter_pack_base_items_grant_pet_scrolls_and_pills` |
| 经验丹 and 飞升 | yes | `exp_pill_script_awards_two_billion`, `second_ascension_relearns_every_stage_skill_at_rank_one_for_free` |
| 土地卷轴 leads to the entrance | partly: no test plays the whole journey in a client | `p0_batch2_teleport_guards_uid_collision_immunity_and_atomic_vending_v3_commit`, `map_guide_renders_combat_power_ladder_and_dispatches_land_scroll_travel` |
| 秘境卷轴 and entry fees | yes | `opening_a_run_needs_the_fee_and_joining_one_is_free`, `a_refused_teleport_returns_the_fee_and_keeps_gold_earned_meanwhile` |
| 华中 without assistant and 免死丹 | yes | `central_china_blocks_afk_and_death_immunity_while_east_allows`, `death_immunity_pill_buff_protects_on_allowed_maps_and_retires_legacy_medallion` |
| 免死丹 in the shop | yes | `v3_hangzhou_grocery_sells_expensive_death_immunity_pill_and_delists_legacy_items`, `death_immunity_pill_use_consumes_one_and_rejects_second_while_active` |
| Drops: tiers, attributes, elites, bosses | yes | `mortal_can_roll_gold_affixes_and_divine_always_has_gold`, `elites_drop_more_than_ordinary_monsters_in_central_china`, `a_boss_drops_like_a_red_elite`, `every_character_can_wear_what_drops_for_them` |
| Drop rates by day, hour and 灵气潮汐 | yes | `resolves_weekday_primetime_weekend_and_holiday`, `luck_tide_picks_two_distinct_central_maps_and_rotates`, `soft_pity_ramps_smoothly_and_resets_on_hit` |
| Enchantment materials in 华东 | yes | `monsters_in_east_china_leave_every_enchantment_material` |
| Wear 3.0 equipment, attributes count | yes | `a_worn_piece_leaves_the_bag_and_gives_its_attributes`, `attributes_heal_every_second_and_make_running_faster`, `the_total_stops_at_what_the_rules_allow` |
| 24 h enchantment | yes | `a_worn_piece_takes_an_enchantment_and_loses_it_after_a_day`, `temp_enchant_lasts_24h_and_rejects_stacking` |
| Filter and one-click recycle | yes | `infinite_bag_handles_1500_equips_filters_and_one_click_recycles`, `composable_equip_filter_supports_or_and_slot_level_affix_modifiers_and_safety_locks`, `xlqy3_single_equip_recycle_all_5_tiers_via_session_action` |
| Item bag and its seven tabs | yes | `item_category_wire_codes_and_classifier_cover_all_seven_categories`, `ten_places_stay_free_and_nothing_is_lost` |
| Repair for 钱 | yes | `money_repair_deducts_tiered_gold_and_composable_filter_persists_over_wire` |
| Amounts above 2.1 billion | yes | `u64_money_handles_well_past_2_1b_without_overflow`, `warehouse_gold_prompts_use_the_source_text_and_v3_u64_digits` |
| Stall without tax | yes | `v3_end_to_end_vending_transfers_enchanted_equip_and_infinite_stack_at_zero_tax`, `a_stall_shows_the_piece_itself`, `v3_stall_tooltip_renders_chinese_money_innate_affixes_and_enchant_countdown` |
| Party, guild, mail, fireworks | yes | `accepting_a_valid_invitation_joins_the_inviter_team`, `claiming_a_mail_grants_its_rewards_once_and_ledgers_them_as_mail` |
| 切磋 and 仇杀 | yes | `town_mutual_duel_damages_and_kills_without_any_criminal_accounting`, `town_duel_against_a_peaceful_player_is_refused` |
| World bosses | yes | `individual_highest_damage_wins_without_party_share`, `simultaneous_rare_world_boss_wave_spawns_all_five_maps_together`, `a_boss_leaves_equipment_for_the_character_who_gets_it`, `a_boss_drops_its_mount_as_a_mount` |
| Coordinates in the chat | yes | `chat_coord_click_walks_on_same_map_and_never_teleports`, `luck_tide_broadcast_includes_clickable_coords` |
| 天兽令 wheel | yes | `hard_pity_guarantees_rare_at_25_and_mythic_at_120`, `live_session_actions_kill_drop_upgrade_enchant_gacha_and_recycle` |
| Mythic pets | yes | `a_mythic_pet_gives_its_passive_while_it_lives`, `the_sixth_hit_is_critical`, `a_splash_strikes_the_monsters_around_the_target`, `a_pet_guards_once_and_then_rests` |
| 灵泉露 | yes | `a_dew_from_a_reward_gives_the_pet_its_days` |
| Mounts with attributes | yes | `a_boss_mount_keeps_its_attributes_when_it_is_upgraded`, `the_pet_before_goes_back_whole` |
| 通天塔 and its weekly ranking | yes | `the_tower_ranking_is_the_characters_own_progress_of_that_week`, `a_finished_week_is_mailed_once_with_the_prize_of_the_ranking` |
| 灵兽谷 and 御风台 | yes | `a_lucky_run_on_a_high_beast_valley_floor_also_gives_a_beast_token`, `wind_terrace_checkpoints_pass_when_their_guards_fall_ridden_or_not` |
| Daily and weekly quests | yes | `a_hand_in_updates_bag_task_log_and_status_and_a_resend_charges_once`, `elites_of_central_china_count_for_their_goal_and_pay_once` |
| Maps named in the rules exist | yes | `c38_all_v3_referenced_maps_exist_in_catalogue_or_dungeon_base_maps` |
| Rules load and are checked at the start | yes | `loads_and_validates_all_repo_v3_configs` |
| One game thread, bounded queues | yes | `game_data_has_no_locks`, `a_player_who_shared_no_change_never_waits_for_storage`, `mailboxes_module_never_uses_unbounded_channels` |

## Not tested yet

- **A real client in a browser.** The browser suites (`production_e2e` and the
  `*_pwright_e2e` suites) have to pass with a web build of this branch before
  it goes to `main`. The new buttons need cases of their own: 穿戴, enchanting
  a worn piece, handing in materials, putting out a pet, creating an account
  in the offline game.
- **The phone client on a real phone.** All 101 tests of the phone suites pass on an
  Android 15 emulator with the 3.0 server (2026-12-25), also the ones for the
  single-player game, the keyboard, the Back key and logic updates. No real phone has
  run it, and the emulator says nothing about speed or graphics memory there.
- **Long runs with many players** after the change to one game thread.

These rules are read at the start. Changing them needs a restart.
