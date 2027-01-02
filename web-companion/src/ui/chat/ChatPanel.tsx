// 聊天 tab: received lines (newest last, kept in view) and a sticky composer.
import { Button, Group, NativeSelect, Stack, Text, TextInput } from '@mantine/core';
import { useContext, useLayoutEffect, useRef } from 'react';
import { MERGED_DETAIL, SystemFilterContext, systemKind, visible } from './system_filter';
import { isSystem, isWhisper } from '../feedback/game_toasts';
import { useUi } from '../shell/ui_state';
import { useDriver } from '../store/driver_context';
import { t } from '../../app/i18n';
import { truncateChatText } from './chat_limit';

const CHANNELS = ['世界', '区域', '附近', '队伍', '帮派', '私聊'];
const PRIVATE = 5;

function kind(line: string): string | undefined {
  if (isWhisper(line) || line.startsWith('【私】')) return 'private';
  if (isSystem(line)) return 'system';
  return undefined;
}

export function ChatPanel({ lines, kinds, summaries, sequence }: {
  readonly summaries: readonly string[];
  readonly lines: readonly string[];
  readonly kinds: readonly number[];
  readonly sequence: number;
}) {
  const driver = useDriver();
  const {draft: {channel, to, text}, editDraft} = useUi();
  const log = useRef<HTMLUListElement>(null);
  const following = useRef(true);
  const { preset, setPreset } = useContext(SystemFilterContext);
  const rows = lines.flatMap((line, i) => {
    if (!visible(kinds[i], preset)) return [];
    let first = i;
    if (summaries[i]) while (kinds[first - 1] === MERGED_DETAIL) first--;
    return [{ line, i, first }];
  });
  const last = rows.at(-1)?.line;
  useLayoutEffect(() => {
    const el = log.current;
    if (el && following.current) el.scrollTop = el.scrollHeight;
  }, [last, lines.length, sequence]);
  return (
    <Stack gap="xs" className="xl-chat-panel">
      <NativeSelect
        aria-label={t('系统')}
        value={preset}
        onChange={(event) => {
          const value = event.currentTarget.value;
          if (value === 'all' || value === 'compact' || value === 'important') setPreset(value);
        }}
        data={[
          { value: 'all', label: t('系统') + ' · ' + t('全部') },
          { value: 'compact', label: t('系统') + ' · ' + t('精简') },
          { value: 'important', label: t('系统') + ' · ' + t('仅重要') },
        ]}
      />
      {rows.length === 0 ? (
        <Text c="dimmed">{t('还没有消息')}</Text>
      ) : (
        <ul className="xl-chat-log" ref={log} onScroll={(event) => {
          const el = event.currentTarget;
          following.current = el.scrollHeight - el.clientHeight - el.scrollTop < 24;
        }} aria-live="polite" aria-label={t("聊天记录")}>
          {rows.map(({ line, i, first }) => (
            <li key={sequence - lines.length + first} data-kind={systemKind(kinds[i]) ? 'system' : kinds[i] ? 'private' : kind(line)}>
              {summaries[i] ? (
                <details>
                  <summary>{summaries[i]}</summary>
                  {lines.slice(first, i + 1).map((detail, offset) => <div key={first + offset}>{detail}</div>)}
                </details>
              ) : line}
            </li>
          ))}
        </ul>
      )}
      <form
        className="xl-chat-composer"
        onSubmit={(event) => {
          event.preventDefault();
          if (text.trim() === '' || (channel === PRIVATE && !to.trim())) return;
          driver.sendChat(channel, text, channel === PRIVATE ? to : '');
          editDraft({text: ''});
        }}
      >
        <Stack gap={6}>
          <Group gap="xs" wrap="nowrap">
            <NativeSelect
              aria-label={t("频道")}
              name="chat-channel"
              value={String(channel)}
              onChange={(event) => editDraft({channel: Number(event.currentTarget.value)})}
              data={CHANNELS.map((name, index) => ({ value: String(index), label: t(name) }))}
            />
            {channel === PRIVATE && (
              <TextInput
                className="xl-row-main"
                aria-label={t("对方")}
                placeholder={t("对方名字")}
                name="chat-to"
                value={to}
                onChange={(event) => editDraft({to: event.currentTarget.value})}
              />
            )}
          </Group>
          <Group gap="xs" wrap="nowrap">
            <TextInput
              className="xl-row-main"
              aria-label={t("内容")}
              placeholder={t("说点什么…")}
              name="chat-text"
              value={text}
              onChange={(event) => editDraft({text: truncateChatText(event.currentTarget.value)})}
            />
            <Button type="submit" disabled={channel === PRIVATE && !to.trim()}>{t('发送')}</Button>
          </Group>
        </Stack>
      </form>
    </Stack>
  );
}
