// Toasts for things the player should notice wherever they are: facade
// notices, server results, 私聊 and 系统 lines, arrivals, and being kicked.
// Only new text since the previous snapshot is shown.
import { notifications, notificationsStore } from '@mantine/notifications';
import { useEffect, useRef } from 'react';
import { freshLines } from '../../app/fresh_lines';
import { Screen, type AppSnapshot } from '../../app/view_model';
import { t } from '../../app/i18n';
import { SUMMABLE_GAIN, systemKind, visible, type SystemPreset } from '../chat/system_filter';

type Tone = 'info' | 'good' | 'bad' | 'whisper' | 'system';
interface ToastRow { message: string; tone: Tone; title?: string; id?: string }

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


function changed(previous: string | undefined, next: string): boolean {
  return next !== '' && next !== previous;
}

/** Diff two snapshots into toasts. Exported for tests. */
export function toastsFor(previous: AppSnapshot, next: AppSnapshot, preset: SystemPreset = 'all'): ToastRow[] {
  const out: ToastRow[] = [];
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
  const count = before && play.chatSequence >= before.chatSequence && play.chatSequence
    ? play.chatSequence - before.chatSequence
    : freshLines(before?.chat ?? [], play.chat).length;
  for (let i = Math.max(0, play.chat.length - count); i < play.chat.length; i++) {
    const kind = play.chatKinds[i];
    if (!visible(kind, preset)) continue;
    const line = play.chatSummaries[i] || play.chat[i];
    if (kind === 2 || (kind === undefined && isWhisper(line))) out.push({ message: line, tone: 'whisper', title: t('私聊') });
    else if (kind === SUMMABLE_GAIN) {
      // Keep one rolling toast even as the oldest receipt falls out of the log.
      out.push({ message: line, tone: 'system', id: 'chat-gain' });
    } else if (systemKind(kind) || (kind === undefined && isSystem(line))) out.push({ message: line, tone: 'system' });
  }
  if (changed(before?.social.guild.result, play.social.guild.result)) {
    out.push({ message: play.social.guild.result, tone: 'info', title: t('帮派') });
  }
  if (changed(before?.social.trade.reason, play.social.trade.reason)) {
    out.push({ message: play.social.trade.reason, tone: 'info', title: t('交易') });
  }
  // Navigation transitions already arrive in notices in the user's language.
  const feedback = play.assistant.config.feedback;
  if (play.assistant.config.synchronized && before?.assistant.config.synchronized && changed(before.assistant.config.feedback, feedback)) {
    out.push({ message: feedback, tone: 'info', title: t('挂机设置') });
  }
  return out;
}

export function useGameToasts(snapshot: AppSnapshot, preset: SystemPreset): void {
  const previous = useRef(snapshot);
  useEffect(() => {
    if (preset !== 'all' || snapshot.screen !== Screen.InWorld) notifications.hide('chat-gain');
  }, [preset, snapshot.screen]);
  useEffect(() => {
    const before = previous.current;
    previous.current = snapshot;
    if (before === snapshot) return;
    for (const item of toastsFor(before, snapshot, preset)) {
      if (!item.id) {
        toast(item.message, item.tone, item.title);
        continue;
      }
      const notice = { id: item.id, message: item.message, color: COLOR[item.tone], autoClose: 3500 };
      notifications.updateState(notificationsStore, (items) => items.some(({id}) => id === notice.id)
        ? items.map((current) => current.id === notice.id ? { ...current, message: notice.message } : current)
        : [...items, notice]);
    }
  }, [snapshot, preset]);
}
