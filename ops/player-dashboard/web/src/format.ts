import { Doing, SessionEnd, type CharacterModel } from './report';

export const PROFESSIONS: Record<string, string> = { Buddhist: '武士', Taoist: '道士', Scholar: '法师' };
export const ASC_CLASSES: Record<string, string> = {
  Mortal: '未转',
  First: '一转',
  Second: '二转',
  Third: '三转',
  Fourth: '四转',
  Fifth: '五转',
};
export const SESSION_ENDS: Record<SessionEnd, string> = {
  [SessionEnd.Online]: '在线中',
  [SessionEnd.Save]: '下线',
  [SessionEnd.Leave]: '断开',
  [SessionEnd.Takeover]: '被新登录顶替',
  [SessionEnd.RestartSave]: '服务器重启',
  [SessionEnd.TrustEnd]: '离线保留到期',
  [SessionEnd.Server]: '服务器重启',
  [SessionEnd.Switch]: '换角色',
};

const pad = (n: number) => String(n).padStart(2, '0');

/** `MM-DD HH:mm` (or `YYYY-MM-DD HH:mm`) in the report's time zone. */
export function formatTime(ms: number | null, tzOffsetMinutes: number, withYear = false): string {
  if (ms === null) return '—';
  const t = new Date(ms + tzOffsetMinutes * 60_000);
  const day = `${pad(t.getUTCMonth() + 1)}-${pad(t.getUTCDate())}`;
  const time = `${pad(t.getUTCHours())}:${pad(t.getUTCMinutes())}`;
  return withYear ? `${t.getUTCFullYear()}-${day} ${time}` : `${day} ${time}`;
}

/** `MM-DD` of a day start in the report's time zone. */
export function formatDay(ms: number, tzOffsetMinutes: number): string {
  return formatTime(ms, tzOffsetMinutes).slice(0, 5);
}

export function formatDuration(ms: number): string {
  const minutes = Math.round(ms / 60_000);
  if (ms > 0 && minutes === 0) return '<1 分';
  const hours = Math.floor(minutes / 60);
  return hours > 0 ? `${hours} 小时 ${minutes % 60} 分` : `${minutes} 分`;
}

export function formatZone(tzOffsetMinutes: number): string {
  const sign = tzOffsetMinutes >= 0 ? '+' : '-';
  const abs = Math.abs(tzOffsetMinutes);
  return `UTC${sign}${Math.floor(abs / 60)}${abs % 60 ? `:${pad(abs % 60)}` : ''}`;
}

/** `Lv120 武士 四转` for a character of the save snapshot. */
export function describeCharacter(info: CharacterModel | undefined): string {
  if (!info) return '';
  const parts = [
    info.level === null ? '' : `Lv${info.level}`,
    PROFESSIONS[info.profession] ?? info.profession,
    ASC_CLASSES[info.ascClass] ?? info.ascClass,
    info.deleted ? '已删' : '',
  ];
  return parts.filter(Boolean).join(' ');
}

/**
 * Evenly spaced buckets of the step series (the most at once inside each), so
 * the chart's x axis is proportional to time.
 */
export function bucketConcurrency(
  points: { atMs: number; count: number }[],
  startMs: number,
  endMs: number,
  bucketMs: number,
): { atMs: number; count: number }[] {
  const out: { atMs: number; count: number }[] = [];
  let index = 0;
  let current = 0;
  for (let at = startMs; at < endMs; at += bucketMs) {
    const until = Math.min(at + bucketMs, endMs);
    let most = current;
    while (index < points.length && points[index].atMs < until) {
      current = points[index].count;
      most = Math.max(most, current);
      index++;
    }
    out.push({ atMs: at, count: most });
  }
  return out;
}

/** What an online player is doing: label and Mantine colour. */
export const DOINGS: Record<Doing, { label: string; color: string }> = {
  [Doing.Idle]: { label: '空闲', color: 'gray' },
  [Doing.Auto]: { label: '挂机', color: 'violet' },
  [Doing.Fighting]: { label: '打怪', color: 'red' },
  [Doing.Questing]: { label: '做任务', color: 'blue' },
  [Doing.Trading]: { label: '买卖', color: 'yellow' },
  [Doing.Upgrading]: { label: '强化装备', color: 'orange' },
  [Doing.Vending]: { label: '摆摊', color: 'lime' },
  [Doing.Dead]: { label: '死亡', color: 'dark' },
  [Doing.Moving]: { label: '走动', color: 'teal' },
  [Doing.Chatting]: { label: '聊天', color: 'cyan' },
};

/** 日志 categories (the save's names): label and Mantine colour. */
export const CATEGORIES: Record<string, { label: string; color: string }> = {
  Combat: { label: '战斗', color: 'red' },
  Drop: { label: '掉落', color: 'grape' },
  Item: { label: '物品', color: 'indigo' },
  Upgrade: { label: '强化', color: 'orange' },
  Trade: { label: '交易', color: 'yellow' },
  Quest: { label: '任务', color: 'blue' },
  Level: { label: '升级', color: 'green' },
  Death: { label: '死亡', color: 'dark' },
  Gold: { label: '金钱', color: 'lime' },
  System: { label: '系统', color: 'gray' },
};

export function category(name: string): { label: string; color: string } {
  return CATEGORIES[name] ?? { label: name || '其他', color: 'gray' };
}

/** `HH:mm:ss` in the report's time zone. */
export function formatClock(ms: number | null, tzOffsetMinutes: number): string {
  if (ms === null) return '—';
  const t = new Date(ms + tzOffsetMinutes * 60_000);
  return `${pad(t.getUTCHours())}:${pad(t.getUTCMinutes())}:${pad(t.getUTCSeconds())}`;
}

/** `刚刚`, `5 分钟前`, `2 小时前`, `3 天前`. */
export function formatAgo(ms: number | null, nowMs: number): string {
  if (ms === null) return '—';
  const seconds = Math.max(0, Math.round((nowMs - ms) / 1000));
  if (seconds < 60) return '刚刚';
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} 分钟前`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours} 小时前`;
  return `${Math.floor(hours / 24)} 天前`;
}

/** Digits grouped by thousands; `—` for none. */
export function formatNumber(value: number | null): string {
  return value === null ? '—' : value.toLocaleString('en-US');
}

/** `+1,200` / `-30` / `0`. */
export function formatSigned(value: number): string {
  return value > 0 ? `+${formatNumber(value)}` : formatNumber(value);
}

/** Chat channels (`Channel` of schema/protocol/common.fbs). */
export const CHANNELS: Record<number, { label: string; color: string }> = {
  0: { label: '世界', color: 'orange' },
  1: { label: '地图', color: 'blue' },
  2: { label: '附近', color: 'teal' },
  3: { label: '队伍', color: 'green' },
  4: { label: '帮派', color: 'grape' },
  5: { label: '私聊', color: 'pink' },
};

export function channel(id: number): { label: string; color: string } {
  return CHANNELS[id] ?? { label: `频道${id}`, color: 'gray' };
}

/** Client commands (`C2sMsg::name`) in the game's words. */
const COMMANDS: Record<string, string> = {
  Move: '移动',
  Run: '跑',
  MoveCommand: '移动',
  PathRequest: '寻路',
  Stand: '站立',
  Sit: '打坐',
  Jump: '跳跃',
  UsePortal: '传送',
  Attack: '攻击',
  ForcedAttack: '强制攻击',
  UseSkill: '技能',
  SkillCommand: '技能',
  CombatObject: '攻击',
  Revive: '复活',
  Pickup: '拾取',
  TalkToNpc: '找 NPC',
  DialogueResponse: '对话',
  QuestAction: '任务',
  TaskCommand: '任务',
  QuestionCommand: '答题',
  Chat: '聊天',
  UseItem: '用物品',
  Equip: '穿装备',
  Unequip: '脱装备',
  MoveItem: '整理背包',
  SortBag: '整理背包',
  SplitItem: '拆分物品',
  DropItem: '丢物品',
  OpenShop: '商店',
  BuyItem: '购买',
  SellItem: '出售',
  TradeCommand: '交易',
  VendingCommand: '摆摊',
  BuyVendingItem: '买摊位',
  Craft: '制作',
  EquipmentUpgrade: '强化',
  EquipmentRefine: '洗练',
  EquipmentInlay: '镶嵌',
  EquipmentRecycle: '回收',
  AssistantStart: '开始挂机',
  AssistantStop: '停止挂机',
  AssistantUpdateConfig: '挂机设置',
  TeamInvite: '组队',
  TeamAccept: '组队',
  TeamLeave: '离队',
  FriendAdd: '加好友',
  Duel: '切磋',
  SetPkMode: 'PK 模式',
  SetMount: '坐骑',
  MapRequest: '读地图',
};

/** `Attack:4,Move:2` → `攻击×4、移动×2`, most first. */
export function describeCommands(text: string): string {
  const counts = new Map<string, number>();
  for (const part of text.split(',')) {
    const [name, n] = part.split(':');
    if (!name) continue;
    const label = COMMANDS[name] ?? name;
    counts.set(label, (counts.get(label) ?? 0) + (Number(n) || 0));
  }
  return [...counts.entries()]
    .sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0]))
    .map(([label, n]) => `${label}×${n}`)
    .join('、');
}
