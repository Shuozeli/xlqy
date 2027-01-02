// The slice of the generated `WebFacade` the driver uses, so tests can run
// the driver against a fake. All game logic stays behind this port in WASM.
import type { AppView } from '../generated/facade/xlqy_web_facade.js';

export const TransportOpen = 0;
export const TransportClose = 1;

export interface FacadePort {
  edit_account(value: string): void;
  edit_password(value: string): void;
  toggle_remember(): void;
  // 记住登录状态: stored login in, storage writes and revoke frames out.
  toggle_remember_login(): void;
  restore_login(stored: string): boolean;
  take_login_store(): string | undefined;
  take_revoke_frame(): Uint8Array | undefined;
  submit_login(): void;
  // 语言 / Language (i18n): sent with the next login; page text via t().
  set_locale(code: string): boolean;
  locale(): string;
  t(source: string): string;
  tf(source: string, values: string[]): string;
  // 注册 / 创建角色.
  registration_form(qq: string, repeat: string): string;
  registration_answer(status: number, body: string): void;
  take_catalogue(): Uint8Array | undefined;
  mailbox_open(): void;
  mailbox_read(id: number): void;
  mailbox_claim(id: number): void;
  mailbox_claim_all(): void;
  quick_bar_assign(id: string, slot: number): boolean;
  open_character_create(): void;
  choose_profession(value: number): void;
  choose_gender(value: number): void;
  edit_character_name(value: string): void;
  submit_character_create(): void;
  back_to_character_select(): void;
  select_character(index: number): void;
  enter_game(): void;
  logout(): void;
  // The engine envelope: the subprotocol to offer, then the one agreed.
  engine_subprotocol(): string;
  set_socket_protocol(selected: string): void;
  on_open(): void;
  on_message(bytes: Uint8Array): void;
  on_close(): void;
  tick(nowMs: number): void;
  next_outgoing(): Uint8Array | undefined;
  next_transport(): number | undefined;
  revision(): number;
  view(): AppView;
  // In-world gameplay (导航, 物品, 商店, 仓库, 对话, 挂机, 聊天).
  on_map_digest(bytes: Uint8Array): void;
  travel_to_map_npc(index: number, talk: boolean): void;
  talk_to_nearby(index: number): void;
  refresh_guide(): void;
  land_travel(name: string): void;
  travel_to_portal(index: number): void;
  stop_travel(): void;
  // 日志: newest page once, next older page, category filter (0 = 全部).
  log_open(): void;
  log_more(): void;
  log_filter(category: number): void;
  // 福利: status, 领取 a 活跃度 chest (tier 0..4), 今日签到.
  welfare_open(): void;
  welfare_claim_chest(tier: number): void;
  welfare_sign_in(): void;
  // 周活跃 chest (tier 0..2), 赛季 level (1..50, 0 = 全部), 成就 by id.
  welfare_claim_weekly(tier: number): void;
  welfare_claim_season(level: number): void;
  welfare_claim_achievement(id: string): void;
  // Header 活动 shortcuts: the 活动大使 menu at a page, without the NPC.
  welfare_open_ambassador(page: string): void;
  // 挂机: status, 任务挂机 task groups, start/stop, 离线挂机 on/off.
  afk_open(): void;
  afk_set_offline(enabled: boolean): void;
  use_item(bagSlot: number): void;
  equip_item(bagSlot: number): void;
  unequip_item(equipSlot: number): void;
  discard_item(bagSlot: number, guard: string, menu: boolean): void;
  deposit_item(bagSlot: number): void;
  withdraw_item(storeSlot: number): void;
  buy_item(index: number, quantity: number): void;
  sell_item(bagSlot: number, quantity: number): void;
  close_panel(): void;
  dialogue_say(index: number): void;
  dialogue_input(text: string): void;
  dialogue_cancel(): void;
  dialogue_close(): void;
  assistant_start(): void;
  assistant_stop(): void;
  send_chat(channel: number, text: string, to: string): void;
  // PK 模式 (0 和平, 1 切磋, 2 仇杀) and 取消退出 of a PK exit countdown.
  set_pk_mode(mode: number): void;
  cancel_logout(): void;
  // 其他地图 (cross-map 前往), 物品管理, 挂机设置, 社交.
  browse_map(name: string): void;
  travel_to_browse_npc(index: number, talk: boolean): void;
  move_item(bagSlot: number, toSlot: number): void;
  split_item(bagSlot: number, quantity: number): void;
  sort_bag(): void;
  allocate_points(stat: number, points: number): void;
  store_batch(deposit: boolean, slots: Uint16Array, guards: BigUint64Array): void;
  store_gold(deposit: boolean, amount: number): void;
  assistant_set_activity(kind: number, enabled: boolean): void;
  assistant_set_basic(key: string, enabled: boolean): void;
  assistant_set_medicine_master(enabled: boolean): void;
  assistant_set_medicine(row: number, enabled: boolean, threshold: number, interval: number, item: string): void;
  assistant_set_meditation(enabled: boolean): void;
  assistant_set_escape(enabled: boolean): void;
  assistant_set_skill_slot(support: boolean, index: number, quick: number): void;
  assistant_set_skill_interval(support: boolean, index: number, seconds: number): void;
  assistant_toggle_skill_slot(support: boolean, index: number): void;
  // 挂机设置 pages: 目标过滤, 打坐, 逃跑, 效率保护, 自动聊天.
  assistant_set_filter_enabled(activity: number, enabled: boolean): void;
  assistant_set_filter_lines(activity: number, lines: string): void;
  assistant_set_attack_grade(row: number, attack: boolean): void;
  assistant_select_all_grades(): void;
  assistant_discard_legacy_filter(activity: number): void;
  assistant_set_meditation_row(row: number, enabled: boolean, threshold: number): void;
  assistant_set_escape_color(row: number, enabled: boolean): void;
  assistant_set_efficiency(enabled: boolean, intervalSeconds: number): void;
  assistant_set_chat(enabled: boolean, channel: number, intervalSeconds: number, lines: string): void;
  assistant_save(): void;
  assistant_revert(): void;
  friend_add(name: string): void;
  friend_remove(name: string): void;
  friend_decision(requester: string, accept: boolean): void;
  team_create(): void;
  team_invite(name: string): void;
  team_decision(leader: string, accept: boolean): void;
  team_application_decision(applicant: string, accept: boolean): void;
  team_leave(): void;
  team_kick(member: number): void;
  team_transfer(member: number): void;
  guild_invitation_decision(guild: string, accept: boolean): void;
  guild_application_decision(applicant: string, accept: boolean): void;
  guild_invite(name: string): void;
  guild_publish_notice(text: string): void;
  guild_delete_notice(notice: number): void;
  guild_assign_rank(member: number, rank: string): void;
  guild_assign_title(member: number, title: string): void;
  guild_kick(member: number, reason: string): void;
  guild_leave(reason: string): void;
  guild_transfer_master(member: number, reason: string): void;
  guild_donate(gold: number): void;
  trade_request(player: number): void;
  trade_decision(requester: string, accept: boolean): void;
  trade_offer_item(bagSlot: number): void;
  trade_remove_item(offerSlot: number): void;
  trade_gold(gold: number): void;
  trade_lock(): void;
  trade_unlock(): void;
  trade_confirm(): void;
  trade_cancel(): void;
}
