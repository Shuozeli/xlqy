import { SessionEnd, type CharacterModel } from './report';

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
