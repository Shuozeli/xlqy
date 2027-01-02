import type { AppView } from '../../src/generated/facade/xlqy_web_facade.js';
import type { FacadePort } from '../../src/app/facade_port';
import type { SocketLike } from '../../src/platform/socket';

/** A freeable stand-in for a wasm-bindgen object. */
export function freeable<T extends object>(fields: T): T & { free(): void; freed: boolean } {
  const value = { ...fields, freed: false, free() {} };
  value.free = () => {
    value.freed = true;
  };
  return value;
}

export function fakeView(fields: Partial<Record<string, unknown>> = {}): AppView {
  return freeable({
    screen: 0,
    status: '',
    account: '',
    remember_account: false,
    remember_login: true,
    characters: [],
    selected: 0,
    can_create_character: false,
    create: undefined,
    sheet: undefined,
    play: undefined,
    ...fields,
  }) as unknown as AppView;
}

export class FakeFacade implements FacadePort {
  calls: string[] = [];
  transport: number[] = [];
  outgoing: Uint8Array[] = [];
  rev = 0;
  view_fields: Partial<Record<string, unknown>> = {};

  private record(call: string): void {
    this.calls.push(call);
    this.rev += 1;
  }
  edit_account(value: string): void {
    this.record(`account:${value}`);
    this.view_fields = { ...this.view_fields, account: value };
  }
  edit_password(): void {
    this.record('password');
  }
  toggle_remember(): void {
    this.record('remember');
    this.view_fields = { ...this.view_fields, remember_account: !this.view_fields.remember_account };
  }
  toggle_remember_login(): void {
    this.record('remember-login');
    this.view_fields = { ...this.view_fields, remember_login: !this.view_fields.remember_login };
  }
  restored: string[] = [];
  login_store: string[] = [];
  revoke_frames: Uint8Array[] = [];
  restore_login(stored: string): boolean {
    this.record(`restore:${stored}`);
    this.restored.push(stored);
    if (stored === 'bad') return false;
    this.transport.push(0);
    return true;
  }
  take_login_store(): string | undefined {
    return this.login_store.shift();
  }
  take_revoke_frame(): Uint8Array | undefined {
    return this.revoke_frames.shift();
  }
  submit_login(): void {
    this.record('submit');
    this.transport.push(0);
  }
  chosen_locale = 'zh';
  set_locale(code: string): boolean {
    if (code !== 'zh' && code !== 'en') return false;
    this.record(`locale:${code}`);
    this.chosen_locale = code;
    return true;
  }
  locale(): string {
    return this.chosen_locale;
  }
  t(source: string): string {
    return this.chosen_locale === 'en' && source === '登录' ? 'Log in' : source;
  }
  tf(source: string, values: string[]): string {
    let index = 0;
    return source.replace(/\$\{[^}]*\}/g, () => values[index++] ?? '');
  }
  registration_form(): string { this.record('register'); return 'form'; }
  registration_answer(): void { this.record('registered'); }
  take_catalogue(): undefined { return undefined; }
  mailbox_open(): void {this.record('mail:open');}
  mailbox_read(id: number): void {this.record('mail:read:' + id);}
  mailbox_claim(id: number): void {this.record('mail:claim:' + id);}
  mailbox_claim_all(): void {this.record('mail:all');}
  quick_bar_assign(id: string, slot: number): boolean {
    this.record('bind:' + id + ':' + slot);
    return true;
  }
  open_character_create(): void {
    this.record('open-create');
  }
  choose_profession(value: number): void {
    this.record(`profession:${value}`);
  }
  choose_gender(value: number): void {
    this.record(`gender:${value}`);
  }
  edit_character_name(value: string): void {
    this.record(`character-name:${value}`);
  }
  submit_character_create(): void {
    this.record('create');
  }
  back_to_character_select(): void {
    this.record('back-to-select');
  }
  select_character(index: number): void {
    this.record(`select:${index}`);
  }
  enter_game(): void {
    this.record('enter');
  }
  logout(): void {
    this.record('logout');
    this.transport.push(1);
  }
  /** The subprotocol each opened socket reported (engine envelope). */
  socket_protocols: string[] = [];
  engine_subprotocol(): string {
    return 'rk1';
  }
  set_socket_protocol(selected: string): void {
    this.socket_protocols.push(selected);
  }
  on_open(): void {
    this.record('open');
    this.outgoing.push(new Uint8Array([4, 0, 0, 0, 1, 2, 3, 4]));
  }
  on_message(bytes: Uint8Array): void {
    this.record(`message:${bytes.length}`);
  }
  on_close(): void {
    this.record('close');
  }
  tick(nowMs: number): void {
    this.calls.push(`tick:${nowMs}`);
  }
  next_outgoing(): Uint8Array | undefined {
    return this.outgoing.shift();
  }
  next_transport(): number | undefined {
    return this.transport.shift();
  }
  revision(): number {
    return this.rev;
  }
  view(): AppView {
    return fakeView(this.view_fields);
  }
  /** Replace view fields as if the server changed the world (next tick publishes). */
  publish(fields: Partial<Record<string, unknown>>): void {
    this.view_fields = { ...this.view_fields, ...fields };
    this.rev += 1;
  }
  on_map_digest(bytes: Uint8Array): void {
    this.record(`map:${bytes.length}`);
  }
  travel_to_map_npc(index: number, talk: boolean): void {
    this.record(`travel-npc:${index}:${talk}`);
  }
  talk_to_nearby(index: number): void {
    this.record(`talk:${index}`);
  }
  refresh_guide(): void {
    this.record('guide');
  }
  land_travel(name: string): void {
    this.record(`land:${name}`);
  }
  travel_to_portal(index: number): void {
    this.record(`portal:${index}`);
  }
  stop_travel(): void {
    this.record('stop');
  }
  log_open(): void {
    this.record('log_open');
  }
  log_more(): void {
    this.record('log_more');
  }
  log_filter(category: number): void {
    this.record(`log_filter:${category}`);
  }
  welfare_open(): void {
    this.record('welfare_open');
  }
  welfare_claim_chest(tier: number): void {
    this.record(`welfare_claim:${tier}`);
  }
  welfare_sign_in(): void {
    this.record('welfare_sign_in');
  }
  welfare_claim_weekly(tier: number): void {
    this.record(`welfare_weekly:${tier}`);
  }
  welfare_claim_season(level: number): void {
    this.record(`welfare_season:${level}`);
  }
  welfare_claim_achievement(id: string): void {
    this.record(`welfare_achievement:${id}`);
  }
  welfare_open_ambassador(page: string): void {
    this.record(`welfare_ambassador:${page}`);
  }
  afk_open(): void {
    this.record('afk_open');
  }
  afk_set_offline(enabled: boolean): void {
    this.record(`afk_offline:${Number(enabled)}`);
  }
  use_item(slot: number): void {
    this.record(`use:${slot}`);
  }
  equip_item(slot: number): void {
    this.record(`equip:${slot}`);
  }
  unequip_item(slot: number): void {
    this.record(`unequip:${slot}`);
  }
  discard_item(slot: number, guard: string, menu: boolean): void {
    this.record((menu ? 'destroy:' : 'drop:') + slot + ':' + guard);
  }
  deposit_item(slot: number): void {
    this.record(`deposit:${slot}`);
  }
  withdraw_item(slot: number): void {
    this.record(`withdraw:${slot}`);
  }
  buy_item(index: number, quantity: number): void {
    this.record(`buy:${index}:${quantity}`);
  }
  sell_item(slot: number, quantity: number): void {
    this.record(`sell:${slot}:${quantity}`);
  }
  close_panel(): void {
    this.record('close-panel');
  }
  dialogue_say(index: number): void {
    this.record(`say:${index}`);
  }
  dialogue_input(text: string): void {
    this.record(`input:${text}`);
  }
  dialogue_cancel(): void {
    this.record('dialogue-cancel');
  }
  dialogue_close(): void {
    this.record('dialogue-close');
  }
  assistant_start(): void {
    this.record('assistant-start');
  }
  assistant_stop(): void {
    this.record('assistant-stop');
  }
  send_chat(channel: number, text: string, to: string): void {
    this.record(`chat:${channel}:${text}:${to}`);
  }
  set_pk_mode(mode: number): void {
    this.record(`pk:${mode}`);
  }
  cancel_logout(): void {
    this.record('cancel-logout');
  }
  browse_map(name: string): void {
    this.record(`browse_map:${name}`);
  }
  travel_to_browse_npc(index: number, talk: boolean): void {
    this.record(`travel_to_browse_npc:${index}:${talk}`);
  }
  move_item(bagSlot: number, toSlot: number): void {
    this.record(`move_item:${bagSlot}:${toSlot}`);
  }
  split_item(bagSlot: number, quantity: number): void {
    this.record(`split_item:${bagSlot}:${quantity}`);
  }
  sort_bag(): void {
    this.record(`sort_bag`);
  }
  allocate_points(stat: number, points: number): void {
    this.record(`allocate_points:${stat}:${points}`);
  }
  store_batch(deposit: boolean, slots: Uint16Array, guards: BigUint64Array): void {
    this.record(`batch:${deposit}:${slots.join(',')}:${guards.join(',')}`);
  }
  store_gold(deposit: boolean, amount: number): void {
    this.record(`store_gold:${deposit}:${amount}`);
  }
  assistant_set_activity(kind: number, enabled: boolean): void {
    this.record(`assistant_set_activity:${kind}:${enabled}`);
  }
  assistant_set_basic(key: string, enabled: boolean): void {
    this.record(`assistant_set_basic:${key}:${enabled}`);
  }
  assistant_set_medicine_master(enabled: boolean): void {
    this.record(`assistant_set_medicine_master:${enabled}`);
  }
  assistant_set_medicine(row: number, enabled: boolean, threshold: number, interval: number, item: string): void {
    this.record(`assistant_set_medicine:${row}:${enabled}:${threshold}:${interval}:${item}`);
  }
  assistant_set_meditation(enabled: boolean): void {
    this.record(`assistant_set_meditation:${enabled}`);
  }
  assistant_set_escape(enabled: boolean): void {
    this.record(`assistant_set_escape:${enabled}`);
  }
  assistant_set_skill_slot(support: boolean, index: number, quick: number): void {
    this.record(`assistant_set_skill_slot:${support}:${index}:${quick}`);
  }
  assistant_set_skill_interval(support: boolean, index: number, seconds: number): void {
    this.record(`assistant_set_skill_interval:${support}:${index}:${seconds}`);
  }
  assistant_toggle_skill_slot(support: boolean, index: number): void {
    this.record(`assistant_toggle_skill_slot:${support}:${index}`);
  }
  assistant_set_filter_enabled(activity: number, enabled: boolean): void {
    this.record(`assistant_set_filter_enabled:${activity}:${enabled}`);
  }
  assistant_set_filter_lines(activity: number, lines: string): void {
    this.record(`assistant_set_filter_lines:${activity}:${lines}`);
  }
  assistant_set_attack_grade(row: number, attack: boolean): void {
    this.record(`assistant_set_attack_grade:${row}:${attack}`);
  }
  assistant_select_all_grades(): void {
    this.record('assistant_select_all_grades');
  }
  assistant_discard_legacy_filter(activity: number): void {
    this.record(`assistant_discard_legacy_filter:${activity}`);
  }
  assistant_set_meditation_row(row: number, enabled: boolean, threshold: number): void {
    this.record(`assistant_set_meditation_row:${row}:${enabled}:${threshold}`);
  }
  assistant_set_escape_color(row: number, enabled: boolean): void {
    this.record(`assistant_set_escape_color:${row}:${enabled}`);
  }
  assistant_set_efficiency(enabled: boolean, intervalSeconds: number): void {
    this.record(`assistant_set_efficiency:${enabled}:${intervalSeconds}`);
  }
  assistant_set_chat(enabled: boolean, channel: number, intervalSeconds: number, lines: string): void {
    this.record(`assistant_set_chat:${enabled}:${channel}:${intervalSeconds}:${lines}`);
  }
  assistant_save(): void {
    this.record(`assistant_save`);
  }
  assistant_revert(): void {
    this.record(`assistant_revert`);
  }
  friend_add(name: string): void {
    this.record(`friend_add:${name}`);
  }
  friend_remove(name: string): void {
    this.record(`friend_remove:${name}`);
  }
  friend_decision(requester: string, accept: boolean): void {
    this.record(`friend_decision:${requester}:${accept}`);
  }
  team_create(): void {
    this.record(`team_create`);
  }
  team_invite(name: string): void {
    this.record(`team_invite:${name}`);
  }
  team_decision(leader: string, accept: boolean): void {
    this.record(`team_decision:${leader}:${accept}`);
  }
  team_application_decision(applicant: string, accept: boolean): void {
    this.record(`team_application_decision:${applicant}:${accept}`);
  }
  team_leave(): void {
    this.record(`team_leave`);
  }
  team_kick(member: number): void {
    this.record(`team_kick:${member}`);
  }
  team_transfer(member: number): void {
    this.record(`team_transfer:${member}`);
  }
  guild_invitation_decision(guild: string, accept: boolean): void {
    this.record(`guild_invitation_decision:${guild}:${accept}`);
  }
  guild_application_decision(applicant: string, accept: boolean): void {
    this.record(`guild_application_decision:${applicant}:${accept}`);
  }
  guild_invite(name: string): void {
    this.record(`guild_invite:${name}`);
  }
  guild_publish_notice(text: string): void {
    this.record(`guild_publish_notice:${text}`);
  }
  guild_delete_notice(notice: number): void {
    this.record(`guild_delete_notice:${notice}`);
  }
  guild_assign_rank(member: number, rank: string): void {
    this.record(`guild_assign_rank:${member}:${rank}`);
  }
  guild_assign_title(member: number, title: string): void {
    this.record(`guild_assign_title:${member}:${title}`);
  }
  guild_kick(member: number, reason: string): void {
    this.record(`guild_kick:${member}:${reason}`);
  }
  guild_leave(reason: string): void {
    this.record(`guild_leave:${reason}`);
  }
  guild_transfer_master(member: number, reason: string): void {
    this.record(`guild_transfer_master:${member}:${reason}`);
  }
  guild_donate(gold: number): void {
    this.record(`guild_donate:${gold}`);
  }
  trade_request(player: number): void {
    this.record(`trade_request:${player}`);
  }
  trade_decision(requester: string, accept: boolean): void {
    this.record(`trade_decision:${requester}:${accept}`);
  }
  trade_offer_item(bagSlot: number): void {
    this.record(`trade_offer_item:${bagSlot}`);
  }
  trade_remove_item(offerSlot: number): void {
    this.record(`trade_remove_item:${offerSlot}`);
  }
  trade_gold(gold: number): void {
    this.record(`trade_gold:${gold}`);
  }
  trade_lock(): void {
    this.record(`trade_lock`);
  }
  trade_unlock(): void {
    this.record(`trade_unlock`);
  }
  trade_confirm(): void {
    this.record(`trade_confirm`);
  }
  trade_cancel(): void {
    this.record(`trade_cancel`);
  }
}

const LOG_FILTERS = ['全部', '战斗', '掉落', '物品', '强化', '交易', '任务', '升级', '死亡', '金钱', '系统'];

/** A wasm-like 日志 view. */
export function fakeLog(fields: Partial<Record<string, unknown>> = {}): unknown {
  return freeable({ filter: 0, filters: LOG_FILTERS, entries: [], has_more: true, loading: false, ...fields });
}

/** A wasm-like flat 任务 view: one unfinished and one finished task, one 任务查询 row. */
export function fakeTasks(fields: Partial<Record<string, unknown>> = {}): unknown {
  return freeable({
    done: 1,
    titles: ['寻人', '除妖'],
    statuses: ['进行中', '已完成'],
    finished: new Uint8Array([0, 1]),
    categories: ['主线', '主线'],
    npcs: ['陈老汉', '韩闯'],
    steps: ['去杭州找韩闯', ''],
    descriptions: ['', ''],
    rewards: ['经验：100', ''],
    objectives: ['击败 野狼 3/10', ''],
    query_npcs: ['陈老汉'],
    query_tasks: ['除妖'],
    query_levels: new Uint32Array([5]),
    query_taken: new Uint8Array([1]),
    ...fields,
  });
}

/** A wasm-like 日志 row. */
export function fakeLogEntry(fields: Partial<Record<string, unknown>> = {}): unknown {
  return freeable({ seq: 1, at_secs: 1_790_000_000, category: '战斗', text: '击败了野猪，经验+20', icon_id: '', ...fields });
}

/** A wasm-like flat 福利 view (one claimable chest, today unsigned). */
export function fakeWelfare(fields: Partial<Record<string, unknown>> = {}): unknown {
  return freeable({
    loaded: true,
    pending: false,
    points: 45,
    points_cap: 100,
    source_labels: ['循环任务'],
    source_points: Uint32Array.from([25]),
    source_max: Uint32Array.from([50]),
    chest_points: Uint32Array.from([20, 40, 60, 80, 100]),
    chest_states: Uint8Array.from([2, 1, 0, 0, 0]),
    chest_contents: ['宝箱20', '宝箱40', '宝箱60', '宝箱80', '宝箱100'],
    account_claimers: 1,
    account_claimers_max: 2,
    account_slot_held: true,
    sign_month: 202611,
    month_days: 30,
    first_weekday: 6,
    sign_mask: 0b111,
    sign_today: 19,
    signed_today: false,
    sign_daily_contents: '钱×10000、元神×10',
    milestone_days: Uint32Array.from([7]),
    milestone_reached: Uint8Array.from([0]),
    milestone_contents: ['强化宝石×2、钱×300'],
    week_item_gold: 20,
    week_item_gold_cap: 500,
    at_level_cap: false,
    exp_remainder: 0,
    exp_per_numen: 100000,
    message: '',
    week_points: 520,
    weekly_points: Uint32Array.from([300, 500, 700]),
    weekly_states: Uint8Array.from([2, 1, 0]),
    weekly_contents: ['周箱300', '周箱500', '周箱700'],
    season_active: true,
    season_id: 1,
    season_name: '第一赛季',
    // 2026-11-16 .. 2026-12-13.
    season_start_day: 20_773,
    season_end_day: 20_800,
    season_points: 1_050,
    season_level: 10,
    season_level_max: 50,
    season_points_per_level: 100,
    season_level_numbers: Uint32Array.from([9, 10, 11]),
    season_level_points: Uint32Array.from([900, 1000, 1100]),
    season_level_states: Uint8Array.from([2, 1, 0]),
    season_level_major: Uint8Array.from([0, 1, 0]),
    season_level_contents: ['钱×5000', '赛季武器', '元神×10'],
    achievement_ids: ['level_30', 'kill_100'],
    achievement_names: ['初窥门径', '百战'],
    achievement_categories: ['成长', '战斗'],
    achievement_descriptions: ['等级达到30', '击败100个怪物'],
    achievement_progress: Uint32Array.from([30, 42]),
    achievement_targets: Uint32Array.from([30, 100]),
    achievement_states: Uint8Array.from([1, 0]),
    achievement_contents: ['经验丹×1', '强化宝石×1'],
    ...fields,
  });
}

/** A wasm-like flat 挂机 view (two 每日委托, one report). */
export function fakeAfk(fields: Partial<Record<string, unknown>> = {}): unknown {
  return freeable({
    loaded: true,
    pending: false,
    result: 0,
    message: '',
    cycle_done_today: 3,
    cycle_max: 10,
    commission_kinds: Uint8Array.from([0, 1]),
    commission_targets: ['野猪', '人参'],
    commission_maps: ['杭州城郊', '天台山'],
    commission_required: Uint32Array.from([20, 5]),
    commission_progress: Uint32Array.from([7, 5]),
    commission_states: Uint8Array.from([1, 2]),
    commission_rewards: ['钱×2000', '元神×5'],
    offline_enabled: false,
    numen_per_hour: 30,
    gold_per_hour: 12000,
    rate_item_names: ['人参'],
    rate_item_milli: Uint32Array.from([2500]),
    sample_days: 3,
    free_left_secs: 28800,
    extra_available_secs: 3600,
    offline_percent: 70,
    has_report: true,
    report_at_secs: 1_790_000_000,
    report_offline_secs: 7200,
    report_settled_secs: 3600,
    report_free_secs: 3000,
    report_extra_secs: 600,
    report_numen: 21,
    report_gold: 8400,
    report_item_names: ['人参'],
    report_item_counts: Uint32Array.from([4]),
    ...fields,
  });
}

/** A wasm-like PlayView with the given map asset and otherwise empty screens. */
export function fakePlay(fields: Partial<Record<string, unknown>> = {}): unknown {
  return freeable({
    navigation: freeable({
      status: '',
      active: false,
      map: '杭州城',
      map_loaded: false,
      map_npcs: [],
      nearby: [],
      guide: [],
      portals: [],
      maps: [],
      browse_map: '',
      browse_loaded: false,
      browse_npcs: [],
      route: [],
    }),
    dialogue: undefined,
    shop: undefined,
    warehouse_open: false,
    assistant: freeable({
      synchronized: false,
      running: false,
      status: '仙侣助手尚未同步',
      statistics: [],
      config: fakeAssistantConfig(),
    }),
    social: fakeSocial(),
    notices: [],
    chat: [], chat_kinds: [], chat_summaries: [], chat_sequence: 0,
    learned: [], bindings: [],
    mailbox: freeable({loaded: false, attention: false, unclaimed: 0, unread: 0, mail_ids: []}),
    map_asset: '',
    log: fakeLog(),
    welfare: fakeWelfare(),
    afk: fakeAfk(),
    tasks: fakeTasks(),
    ...fields,
  });
}

export class FakeSocket implements SocketLike {
  binaryType = 'blob';
  readyState = 0;
  protocol = '';
  sent: Uint8Array[] = [];
  closed: Array<number | undefined> = [];
  onopen: ((ev: unknown) => void) | null = null;
  onclose: ((ev: unknown) => void) | null = null;
  onmessage: ((ev: { data: unknown }) => void) | null = null;
  onerror: ((ev: unknown) => void) | null = null;

  constructor(
    readonly url: string,
    readonly offered?: string,
  ) {}

  send(data: Uint8Array): void {
    this.sent.push(data);
  }
  close(code?: number): void {
    this.closed.push(code);
    this.readyState = 3;
  }
  /** The server accepts the upgrade, agreeing to `protocol` ('' for none). */
  serverOpens(protocol = ''): void {
    this.readyState = 1;
    this.protocol = protocol;
    this.onopen?.({});
  }
  serverCloses(): void {
    this.readyState = 3;
    this.onclose?.({});
  }
}

/** A wasm-like 挂机设置 form view (not yet synchronized unless overridden). */
export function fakeAssistantConfig(fields: Partial<Record<string, unknown>> = {}): unknown {
  return freeable({
    synchronized: false,
    editable: false,
    dirty: false,
    saving: false,
    can_save: false,
    feedback: '尚未同步服务端配置',
    problem: '',
    activities: [],
    basics: [],
    medicine_enabled: false,
    medicine: [],
    meditation_enabled: false,
    escape_enabled: false,
    attack_slots: [],
    support_slots: [],
    ...fields,
  });
}

function side(): unknown {
  return freeable({ gold: '0', locked: false, confirmed: false, items: [] });
}

/** A wasm-like empty social view. */
export function fakeSocial(fields: Partial<Record<string, unknown>> = {}): unknown {
  return freeable({
    friend_requests: [],
    team: freeable({ in_team: false, is_leader: false, members: [], invitations: [], applications: [] }),
    guild: freeable({
      joined: false,
      name: '',
      info: [],
      members: [],
      notices: [],
      invitations: [],
      applications: [],
      result: '',
    }),
    trade: freeable({ active: false, partner: '', mine: side(), theirs: side(), reason: '', invitations: [] }),
    nearby_players: [],
    ...fields,
  });
}
