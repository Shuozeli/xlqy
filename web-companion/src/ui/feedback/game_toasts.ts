// Toasts for things the player should notice wherever they are: facade
// notices, server results, 私聊 and 系统 lines, arrivals, and being kicked.
// Only new text since the previous snapshot is shown.
import { notifications } from '@mantine/notifications';
import { useEffect, useRef } from 'react';
import { freshLines } from '../../app/fresh_lines';
import { Screen, type AppSnapshot } from '../../app/view_model';
import { t } from '../../app/i18n';

type Tone = 'info' | 'good' | 'bad' | 'whisper' | 'system';

const COLOR: Record<Tone, string> = { info: 'blue', good: 'teal', bad: 'red', whisper: 'grape', system: 'orange' };

export function toast(message: string, tone: Tone = 'info', title?: string): void {
  notifications.show({ message, title, color: COLOR[tone], autoClose: tone === 'bad' ? 6000 : 3500 });
}

/** 【私】 lines from someone else (not 你对X说). */
export function isWhisper(line: string): boolean {
  return line.startsWith('【私】') && !line.startsWith('【私】你对');
}

export function isSystem(line: string): boolean {
  return line.startsWith('【系】') || line.startsWith('【GM】');
}

const ARRIVAL = /^(已到达|已进入|无法到达|没有通往)|被打断/;

function changed(previous: string | undefined, next: string): boolean {
  return next !== '' && next !== previous;
}

/** Diff two snapshots into toasts. Exported for tests. */
export function toastsFor(previous: AppSnapshot, next: AppSnapshot): Array<{ message: string; tone: Tone; title?: string }> {
  const out: Array<{ message: string; tone: Tone; title?: string }> = [];
  if (previous.screen === Screen.InWorld && next.screen !== Screen.InWorld) {
    if (next.status !== '') out.push({ message: next.status, tone: 'bad', title: t('已离开游戏') });
    return out;
  }
  if (next.screen !== Screen.InWorld) return out;
  if (previous.screen === Screen.InWorld && changed(previous.status, next.status)) {
    out.push({ message: next.status, tone: 'info' });
  }
  const before = previous.play;
  const play = next.play;
  if (!play) return out;
  for (const line of freshLines(before?.notices ?? [], play.notices)) out.push({ message: line, tone: 'info' });
  for (const line of freshLines(before?.chat ?? [], play.chat)) {
    if (isWhisper(line)) out.push({ message: line, tone: 'whisper', title: t('私聊') });
    else if (isSystem(line)) out.push({ message: line, tone: 'system' });
  }
  if (changed(before?.social.guild.result, play.social.guild.result)) {
    out.push({ message: play.social.guild.result, tone: 'info', title: t('帮派') });
  }
  if (changed(before?.social.trade.reason, play.social.trade.reason)) {
    out.push({ message: play.social.trade.reason, tone: 'info', title: t('交易') });
  }
  const nav = play.navigation.status;
  if (changed(before?.navigation.status, nav) && ARRIVAL.test(nav)) {
    out.push({ message: nav, tone: /^已/.test(nav) ? 'good' : 'bad', title: t('导航') });
  }
  const feedback = play.assistant.config.feedback;
  if (play.assistant.config.synchronized && before?.assistant.config.synchronized && changed(before.assistant.config.feedback, feedback)) {
    out.push({ message: feedback, tone: 'info', title: t('挂机设置') });
  }
  return out;
}

export function useGameToasts(snapshot: AppSnapshot): void {
  const previous = useRef(snapshot);
  useEffect(() => {
    const before = previous.current;
    previous.current = snapshot;
    if (before === snapshot) return;
    for (const item of toastsFor(before, snapshot)) toast(item.message, item.tone, item.title);
  }, [snapshot]);
}
