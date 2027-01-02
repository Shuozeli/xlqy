// Typed intents beyond the core driver: 其他地图, 物品管理, 挂机设置, 社交.
// Each method forwards one call to the WASM facade through the driver's pump;
// names, slots and rules are resolved in Rust.
import type { FacadePort } from './facade_port';

type Run = (call: () => void) => void;

export class InventoryActions {
  constructor(
    private readonly facade: FacadePort,
    private readonly run: Run,
  ) {}
  move(slot: number, to: number): void {
    this.run(() => this.facade.move_item(slot, to));
  }
  split(slot: number, quantity: number): void {
    this.run(() => this.facade.split_item(slot, quantity));
  }
  sort(): void {
    this.run(() => this.facade.sort_bag());
  }
  allocate(stat: number, points: number): void {
    this.run(() => this.facade.allocate_points(stat, points));
  }
  storeBatch(deposit: boolean, picks: readonly { slot: number; guard: string }[]): void {
    const slots = Uint16Array.from(picks, (p) => p.slot);
    const guards = BigUint64Array.from(picks.map((p) => BigInt(p.guard)));
    this.run(() => this.facade.store_batch(deposit, slots, guards));
  }
  storeGold(deposit: boolean, amount: number): void {
    this.run(() => this.facade.store_gold(deposit, amount));
  }
}

export class AssistantConfigActions {
  constructor(
    private readonly facade: FacadePort,
    private readonly run: Run,
  ) {}
  activity(kind: number, enabled: boolean): void {
    this.run(() => this.facade.assistant_set_activity(kind, enabled));
  }
  basic(key: string, enabled: boolean): void {
    this.run(() => this.facade.assistant_set_basic(key, enabled));
  }
  medicineMaster(enabled: boolean): void {
    this.run(() => this.facade.assistant_set_medicine_master(enabled));
  }
  medicine(row: number, enabled: boolean, threshold: number, interval: number, item: string): void {
    this.run(() => this.facade.assistant_set_medicine(row, enabled, threshold, interval, item));
  }
  meditation(enabled: boolean): void {
    this.run(() => this.facade.assistant_set_meditation(enabled));
  }
  escape(enabled: boolean): void {
    this.run(() => this.facade.assistant_set_escape(enabled));
  }
  skillSlot(support: boolean, index: number, quick: number): void {
    this.run(() => this.facade.assistant_set_skill_slot(support, index, quick));
  }
  skillInterval(support: boolean, index: number, seconds: number): void {
    this.run(() => this.facade.assistant_set_skill_interval(support, index, seconds));
  }
  toggleSkillSlot(support: boolean, index: number): void {
    this.run(() => this.facade.assistant_toggle_skill_slot(support, index));
  }
  filterEnabled(activity: number, enabled: boolean): void {
    this.run(() => this.facade.assistant_set_filter_enabled(activity, enabled));
  }
  filterLines(activity: number, lines: string): void {
    this.run(() => this.facade.assistant_set_filter_lines(activity, lines));
  }
  attackGrade(row: number, attack: boolean): void {
    this.run(() => this.facade.assistant_set_attack_grade(row, attack));
  }
  selectAllGrades(): void {
    this.run(() => this.facade.assistant_select_all_grades());
  }
  discardLegacyFilter(activity: number): void {
    this.run(() => this.facade.assistant_discard_legacy_filter(activity));
  }
  meditationRow(row: number, enabled: boolean, threshold: number): void {
    this.run(() => this.facade.assistant_set_meditation_row(row, enabled, threshold));
  }
  escapeColor(row: number, enabled: boolean): void {
    this.run(() => this.facade.assistant_set_escape_color(row, enabled));
  }
  efficiency(enabled: boolean, intervalSeconds: number): void {
    this.run(() => this.facade.assistant_set_efficiency(enabled, intervalSeconds));
  }
  chat(enabled: boolean, channel: number, intervalSeconds: number, lines: string): void {
    this.run(() => this.facade.assistant_set_chat(enabled, channel, intervalSeconds, lines));
  }
  save(): void {
    this.run(() => this.facade.assistant_save());
  }
  revert(): void {
    this.run(() => this.facade.assistant_revert());
  }
}

export class SocialActions {
  constructor(
    private readonly facade: FacadePort,
    private readonly run: Run,
  ) {}
  friendAdd(name: string): void {
    this.run(() => this.facade.friend_add(name));
  }
  friendRemove(name: string): void {
    this.run(() => this.facade.friend_remove(name));
  }
  friendDecision(requester: string, accept: boolean): void {
    this.run(() => this.facade.friend_decision(requester, accept));
  }
  teamCreate(): void {
    this.run(() => this.facade.team_create());
  }
  teamInvite(name: string): void {
    this.run(() => this.facade.team_invite(name));
  }
  teamDecision(leader: string, accept: boolean): void {
    this.run(() => this.facade.team_decision(leader, accept));
  }
  teamApplicationDecision(applicant: string, accept: boolean): void {
    this.run(() => this.facade.team_application_decision(applicant, accept));
  }
  teamLeave(): void {
    this.run(() => this.facade.team_leave());
  }
  teamKick(member: number): void {
    this.run(() => this.facade.team_kick(member));
  }
  teamTransfer(member: number): void {
    this.run(() => this.facade.team_transfer(member));
  }
  guildInvitationDecision(guild: string, accept: boolean): void {
    this.run(() => this.facade.guild_invitation_decision(guild, accept));
  }
  guildApplicationDecision(applicant: string, accept: boolean): void {
    this.run(() => this.facade.guild_application_decision(applicant, accept));
  }
  guildInvite(name: string): void {
    this.run(() => this.facade.guild_invite(name));
  }
  guildPublishNotice(text: string): void {
    this.run(() => this.facade.guild_publish_notice(text));
  }
  guildDeleteNotice(notice: number): void {
    this.run(() => this.facade.guild_delete_notice(notice));
  }
  guildAssignRank(member: number, rank: string): void {
    this.run(() => this.facade.guild_assign_rank(member, rank));
  }
  guildAssignTitle(member: number, title: string): void {
    this.run(() => this.facade.guild_assign_title(member, title));
  }
  guildKick(member: number, reason: string): void {
    this.run(() => this.facade.guild_kick(member, reason));
  }
  guildLeave(reason: string): void {
    this.run(() => this.facade.guild_leave(reason));
  }
  guildTransferMaster(member: number, reason: string): void {
    this.run(() => this.facade.guild_transfer_master(member, reason));
  }
  guildDonate(gold: number): void {
    this.run(() => this.facade.guild_donate(gold));
  }
  tradeRequest(player: number): void {
    this.run(() => this.facade.trade_request(player));
  }
  tradeDecision(requester: string, accept: boolean): void {
    this.run(() => this.facade.trade_decision(requester, accept));
  }
  tradeOfferItem(slot: number): void {
    this.run(() => this.facade.trade_offer_item(slot));
  }
  tradeRemoveItem(slot: number): void {
    this.run(() => this.facade.trade_remove_item(slot));
  }
  tradeGold(gold: number): void {
    this.run(() => this.facade.trade_gold(gold));
  }
  tradeLock(): void {
    this.run(() => this.facade.trade_lock());
  }
  tradeUnlock(): void {
    this.run(() => this.facade.trade_unlock());
  }
  tradeConfirm(): void {
    this.run(() => this.facade.trade_confirm());
  }
  tradeCancel(): void {
    this.run(() => this.facade.trade_cancel());
  }
}
