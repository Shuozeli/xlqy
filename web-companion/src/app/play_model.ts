// Plain copies of the facade's in-world gameplay projection (导航, 对话, 商店,
// 仓库, 挂机, 消息, 聊天). Every wasm-heap object is freed after copying.
import type {
  AssistantView,
  DialogueView,
  LogView,
  MailboxView,
  NavTargetView,
  NavigationView,
  PlayView,
  ShopView,
  TaskLogView,
  WelfareView,
} from '../generated/facade/xlqy_web_facade.js';
import { type Afk, toAfk } from './afk_model';
import { type AssistantConfig, type Social, toAssistantConfig, toSocial } from './social_model';
import { take } from './take';
import { t, tf } from './i18n';

export interface NavTarget {
  readonly name: string;
  readonly where: string;
  /** Task mark over the NPC (source 任务标志/问号): '!', '?' or ''. */
  readonly mark: string;
}

export interface GuideMap {
  readonly name: string;
  readonly label: string;
  readonly track: number;
  readonly range: string;
  readonly status: number;
  readonly selectable: boolean;
}

export interface Navigation {
  readonly guide: readonly GuideMap[];
  readonly status: string;
  readonly active: boolean;
  readonly map: string;
  readonly mapLoaded: boolean;
  readonly mapNpcs: readonly NavTarget[];
  readonly nearby: readonly NavTarget[];
  readonly portals: readonly NavTarget[];
  /** 其他地图 the route planner knows. */
  readonly maps: readonly string[];
  readonly browseMap: string;
  readonly browseLoaded: boolean;
  readonly browseNpcs: readonly NavTarget[];
  /** Remaining maps of the active cross-map 前往. */
  readonly route: readonly string[];
}

export interface Dialogue {
  readonly speaker: string;
  readonly text: string;
  readonly choices: readonly string[];
  readonly awaitingReply: boolean;
  readonly wantsInput: boolean;
  readonly canCancel: boolean;
}

export interface ShopRow {
  readonly name: string;
  readonly price: string;
  readonly iconId: string;
  readonly available: boolean;
  /** Largest quantity one purchase may ask for; 1 = buy exactly one (no input). */
  readonly maxQuantity: number;
}

export interface Shop {
  readonly title: string;
  readonly rows: readonly ShopRow[];
  /** 藏珍阁 money left (e.g. "100000钱"); empty for an NPC shop. */
  readonly balance: string;
}

export interface Assistant {
  readonly synchronized: boolean;
  readonly running: boolean;
  readonly status: string;
  readonly statistics: ReadonlyArray<{ readonly label: string; readonly value: string }>;
  readonly config: AssistantConfig;
}

export interface LogEntry {
  readonly seq: number;
  /** Unix seconds. */
  readonly at: number;
  readonly category: string;
  readonly text: string;
  readonly iconId: string;
}

/** 日志: entries of the active filter, newest first. */
export interface Log {
  readonly filter: number;
  /** Filter labels by category value (全部, 战斗, …). */
  readonly filters: readonly string[];
  readonly entries: readonly LogEntry[];
  readonly hasMore: boolean;
  readonly loading: boolean;
}

export interface Task {
  readonly title: string;
  readonly status: string;
  readonly finished: boolean;
  readonly category: string;
  readonly npcs: string;
  /** What to do next. */
  readonly step: string;
  readonly description: string;
  readonly reward: string;
  /** Objective lines with progress (`击败 野狼 3/10`). */
  readonly objectives: readonly string[];
}

export interface TaskQueryRow {
  readonly npc: string;
  readonly task: string;
  readonly level: number;
  readonly taken: boolean;
}

/** 任务: the task log and 任务查询 (names already in the session language). */
export interface Tasks {
  readonly done: number;
  readonly list: readonly Task[];
  readonly query: readonly TaskQueryRow[];
}

/** Facade `chest_states` values (`projection::welfare::CHEST_*`). */
export const WELFARE_CHEST_CLAIMABLE = 1;
export const WELFARE_CHEST_CLAIMED = 2;

/** 福利: 活跃度, chests, 签到 calendar (server status). */
export interface Welfare {
  readonly loaded: boolean;
  readonly pending: boolean;
  readonly points: number;
  readonly pointsCap: number;
  readonly sources: ReadonlyArray<{ readonly label: string; readonly points: number; readonly maxPoints: number }>;
  readonly chests: ReadonlyArray<{
    readonly tier: number;
    readonly pointsRequired: number;
    readonly claimed: boolean;
    readonly claimable: boolean;
    readonly contents: string;
  }>;
  readonly accountLine: string;
  readonly monthLabel: string;
  /** 0 = 周一. */
  readonly firstWeekday: number;
  readonly days: ReadonlyArray<{ readonly day: number; readonly signed: boolean; readonly today: boolean }>;
  readonly signedToday: boolean;
  readonly signedCount: number;
  readonly signDailyContents: string;
  readonly milestones: ReadonlyArray<{ readonly days: number; readonly reached: boolean; readonly contents: string }>;
  readonly expLine: string;
  readonly message: string;
  /** 周活跃 (Monday 00:00 reset). */
  readonly weekPoints: number;
  readonly weeklyChests: readonly WelfareReward[];
  readonly season: WelfareSeason;
  readonly achievements: readonly WelfareAchievement[];
}

/** One 周活跃 chest; `tier` is the claim argument. */
export interface WelfareReward {
  readonly tier: number;
  readonly pointsRequired: number;
  readonly claimed: boolean;
  readonly claimable: boolean;
  readonly contents: string;
}

export interface WelfareSeasonLevel {
  readonly level: number;
  readonly pointsRequired: number;
  readonly claimed: boolean;
  readonly claimable: boolean;
  /** A fixed equipment milestone (10/25/40/50). */
  readonly major: boolean;
  readonly contents: string;
}

/** 赛季 track (4 weeks, free; unclaimed levels expire with the season). */
export interface WelfareSeason {
  readonly active: boolean;
  readonly name: string;
  /** e.g. `11月16日–12月13日`. */
  readonly dateRange: string;
  readonly points: number;
  readonly level: number;
  readonly levelMax: number;
  /** Points earned toward the next level / needed (0/0 at the max level). */
  readonly nextProgress: number;
  readonly nextNeeded: number;
  readonly levels: readonly WelfareSeasonLevel[];
  readonly anyClaimable: boolean;
}

export interface WelfareAchievement {
  readonly id: string;
  readonly name: string;
  readonly category: string;
  readonly description: string;
  readonly progress: number;
  readonly target: number;
  readonly claimed: boolean;
  readonly claimable: boolean;
  readonly contents: string;
}

/** Server calendar day number (days since 1970-01-01) → `11月16日`. */
export function welfareDayLabel(day: number): string {
  const date = new Date(day * 86_400_000);
  return tf('${date.getUTCMonth() + 1}月${date.getUTCDate()}日', [date.getUTCMonth() + 1, date.getUTCDate()]);
}

export interface Play {
  readonly navigation: Navigation;
  readonly dialogue: Dialogue | null;
  readonly shop: Shop | null;
  readonly warehouseOpen: boolean;
  readonly assistant: Assistant;
  readonly notices: readonly string[];
  readonly chat: readonly string[];
  readonly chatKinds: readonly number[];
  readonly chatSummaries: readonly string[];
  readonly chatSequence: number;
  readonly mailbox: ReturnType<typeof mailbox>;
  readonly bindings: readonly string[];
  readonly learned: readonly {id: string; name: string; refusal: string}[];
  readonly social: Social;
  readonly mapAsset: string;
  readonly log: Log;
  readonly welfare: Welfare;
  /** 任务挂机, 每日委托, 离线挂机. */
  readonly afk: Afk;
  readonly tasks: Tasks;
}

function target(row: NavTargetView): NavTarget {
  return take(row, (r) => ({ name: r.name, where: r.where_text, mark: r.mark }));
}

function navigation(value: NavigationView): Navigation {
  return take(value, (n) => ({
    status: n.status,
    active: n.active,
    map: n.map,
    mapLoaded: n.map_loaded,
    mapNpcs: n.map_npcs.map(target),
    nearby: n.nearby.map(target),
    portals: n.portals.map(target),
    guide: n.guide.map((row) => take(row, (r) => ({
      name: r.name, label: r.label, track: r.track, range: r.range, status: r.status, selectable: r.selectable,
    }))),
    maps: n.maps,
    browseMap: n.browse_map,
    browseLoaded: n.browse_loaded,
    browseNpcs: n.browse_npcs.map(target),
    route: n.route,
  }));
}

function dialogue(value: DialogueView): Dialogue {
  return take(value, (d) => ({
    speaker: d.speaker,
    text: d.text,
    choices: d.choices,
    awaitingReply: d.awaiting_reply,
    wantsInput: d.wants_input,
    canCancel: d.can_cancel,
  }));
}

function shop(value: ShopView): Shop {
  return take(value, (s) => ({
    title: s.title,
    balance: s.balance,
    rows: s.rows.map((row) =>
      take(row, (r) => ({
        name: r.name,
        price: r.price,
        iconId: r.icon_id,
        available: r.available,
        maxQuantity: r.max_quantity,
      })),
    ),
  }));
}

function assistant(value: AssistantView): Assistant {
  return take(value, (a) => ({
    synchronized: a.synchronized,
    running: a.running,
    status: a.status,
    statistics: a.statistics.map((row) => take(row, (r) => ({ label: r.label, value: r.value }))),
    config: toAssistantConfig(a.config),
  }));
}

function log(value: LogView): Log {
  return take(value, (l) => ({
    filter: l.filter,
    filters: l.filters,
    entries: l.entries.map((row) =>
      take(row, (r) => ({ seq: r.seq, at: r.at_secs, category: r.category, text: r.text, iconId: r.icon_id })),
    ),
    hasMore: l.has_more,
    loading: l.loading,
  }));
}

/** Flat facade arrays → rows. */
function tasks(value: TaskLogView): Tasks {
  return take(value, (v) => {
    const finished = Array.from(v.finished);
    const { statuses, categories, npcs, steps, descriptions, rewards, objectives } = v;
    const levels = Array.from(v.query_levels);
    const taken = Array.from(v.query_taken);
    const queryTasks = v.query_tasks;
    return {
      done: v.done,
      list: v.titles.map((title, index) => ({
        title,
        status: statuses[index] ?? '',
        finished: finished[index] === 1,
        category: categories[index] ?? '',
        npcs: npcs[index] ?? '',
        step: steps[index] ?? '',
        description: descriptions[index] ?? '',
        reward: rewards[index] ?? '',
        objectives: (objectives[index] ?? '').split('\n').filter((line) => line !== ''),
      })),
      query: v.query_npcs.map((npc, index) => ({
        npc,
        task: queryTasks[index] ?? '',
        level: levels[index] ?? 0,
        taken: taken[index] === 1,
      })),
    };
  });
}

/** Flat facade arrays → rows; Chinese labels are formatted here. */
function welfare(value: WelfareView): Welfare {
  return take(value, (w) => {
    const sourcePoints = Array.from(w.source_points);
    const sourceMax = Array.from(w.source_max);
    const chestStates = Array.from(w.chest_states);
    const chestContents = w.chest_contents;
    const milestoneReached = Array.from(w.milestone_reached);
    const milestoneContents = w.milestone_contents;
    const weeklyStates = Array.from(w.weekly_states);
    const weeklyContents = w.weekly_contents;
    const levelPoints = Array.from(w.season_level_points);
    const levelStates = Array.from(w.season_level_states);
    const levelMajor = Array.from(w.season_level_major);
    const levelContents = w.season_level_contents;
    const levels = Array.from(w.season_level_numbers).map((level, index) => ({
      level,
      pointsRequired: levelPoints[index] ?? 0,
      claimed: levelStates[index] === WELFARE_CHEST_CLAIMED,
      claimable: levelStates[index] === WELFARE_CHEST_CLAIMABLE,
      major: levelMajor[index] === 1,
      contents: levelContents[index] ?? '',
    }));
    const perLevel = w.season_points_per_level;
    const atMax = w.season_level >= w.season_level_max;
    const achievementProgress = Array.from(w.achievement_progress);
    const achievementTargets = Array.from(w.achievement_targets);
    const achievementStates = Array.from(w.achievement_states);
    const achievementNames = w.achievement_names;
    const achievementCategories = w.achievement_categories;
    const achievementDescriptions = w.achievement_descriptions;
    const achievementContents = w.achievement_contents;
    const days = Array.from({ length: w.month_days }, (_, index) => ({
      day: index + 1,
      signed: (w.sign_mask & (1 << index)) !== 0,
      today: index + 1 === w.sign_today,
    }));
    return {
      loaded: w.loaded,
      pending: w.pending,
      points: w.points,
      pointsCap: w.points_cap,
      sources: w.source_labels.map((label, index) => ({
        label,
        points: sourcePoints[index] ?? 0,
        maxPoints: sourceMax[index] ?? 0,
      })),
      chests: Array.from(w.chest_points).map((points, tier) => ({
        tier,
        pointsRequired: points,
        claimed: chestStates[tier] === WELFARE_CHEST_CLAIMED,
        claimable: chestStates[tier] === WELFARE_CHEST_CLAIMABLE,
        contents: chestContents[tier] ?? '',
      })),
      accountLine:
        tf('本账号今日已有${w.account_claimers}/${w.account_claimers_max}个角色领取宝箱', [w.account_claimers, w.account_claimers_max]) +
        (w.account_slot_held ? t('（含本角色）') : ''),
      monthLabel: tf('${Math.floor(w.sign_month / 100)}年${w.sign_month % 100}月', [Math.floor(w.sign_month / 100), w.sign_month % 100]),
      firstWeekday: w.first_weekday,
      days,
      signedToday: w.signed_today,
      signedCount: days.filter((day) => day.signed).length,
      signDailyContents: w.sign_daily_contents,
      milestones: Array.from(w.milestone_days).map((daysRequired, index) => ({
        days: daysRequired,
        reached: milestoneReached[index] === 1,
        contents: milestoneContents[index] ?? '',
      })),
      expLine: w.at_level_cap && w.exp_per_numen > 0
        ? tf('已到等级上限：经验按${w.exp_per_numen}点换1元神，当前累计${w.exp_remainder}点', [w.exp_per_numen, w.exp_remainder])
        : '',
      message: w.message,
      weekPoints: w.week_points,
      weeklyChests: Array.from(w.weekly_points).map((points, tier) => ({
        tier,
        pointsRequired: points,
        claimed: weeklyStates[tier] === WELFARE_CHEST_CLAIMED,
        claimable: weeklyStates[tier] === WELFARE_CHEST_CLAIMABLE,
        contents: weeklyContents[tier] ?? '',
      })),
      season: {
        active: w.season_active,
        name: w.season_name,
        dateRange: w.season_active
          ? `${welfareDayLabel(w.season_start_day)}–${welfareDayLabel(w.season_end_day)}`
          : '',
        points: w.season_points,
        level: w.season_level,
        levelMax: w.season_level_max,
        nextProgress: atMax || perLevel === 0 ? 0 : Math.max(0, w.season_points - w.season_level * perLevel),
        nextNeeded: atMax ? 0 : perLevel,
        levels,
        anyClaimable: levels.some((level) => level.claimable),
      },
      achievements: w.achievement_ids.map((id, index) => ({
        id,
        name: achievementNames[index] ?? '',
        category: achievementCategories[index] ?? '',
        description: achievementDescriptions[index] ?? '',
        progress: achievementProgress[index] ?? 0,
        target: achievementTargets[index] ?? 0,
        claimed: achievementStates[index] === WELFARE_CHEST_CLAIMED,
        claimable: achievementStates[index] === WELFARE_CHEST_CLAIMABLE,
        contents: achievementContents[index] ?? '',
      })),
    };
  });
}

function mailbox(value: MailboxView) {
  return take(value, (m) => {
    const {mail_titles, mail_bodies, mail_senders, mail_read, mail_claimable, mail_rewards} = m;
    return {
      loaded: m.loaded, pending: m.pending, attention: m.attention,
      unclaimed: m.unclaimed, unread: m.unread, message: m.message,
      rows: Array.from(m.mail_ids, (id, i) => ({
        id, title: mail_titles[i], body: mail_bodies[i], sender: mail_senders[i],
        read: !!mail_read[i], claimable: !!mail_claimable[i], rewards: mail_rewards[i],
      })),
    };
  });
}

export function toPlay(value: PlayView): Play {
  return take(value, (p) => {
    const talk = p.dialogue;
    const store = p.shop;
    return {
      navigation: navigation(p.navigation),
      dialogue: talk ? dialogue(talk) : null,
      shop: store ? shop(store) : null,
      warehouseOpen: p.warehouse_open,
      assistant: assistant(p.assistant),
      notices: p.notices,
      chat: p.chat,
      chatKinds: Array.from(p.chat_kinds),
      chatSummaries: Array.from(p.chat_summaries),
      chatSequence: p.chat_sequence,
      mailbox: mailbox(p.mailbox),
      bindings: p.bindings,
      learned: p.learned.map((skill) => take(skill, (s) => ({ id: s.id, name: s.name, refusal: s.pick_refusal }))),
      social: toSocial(p.social),
      mapAsset: p.map_asset,
      log: log(p.log),
      welfare: welfare(p.welfare),
      afk: toAfk(p.afk),
      tasks: tasks(p.tasks),
    };
  });
}
