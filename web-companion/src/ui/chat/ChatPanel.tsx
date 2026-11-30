// 聊天 tab: received lines (newest last, kept in view) and a sticky composer.
import { Button, Group, NativeSelect, Stack, Text, TextInput } from '@mantine/core';
import { useEffect, useRef, useState } from 'react';
import { isSystem, isWhisper } from '../feedback/game_toasts';
import { useUi } from '../shell/ui_state';
import { useDriver } from '../store/driver_context';
import { t } from '../../app/i18n';
import { truncateChatText } from './chat_limit';

const CHANNELS = ['世界', '区域', '附近', '队伍', '帮派', '私聊'];
const NEAR = 2;
const PRIVATE = 5;

function kind(line: string): string | undefined {
  if (isWhisper(line) || line.startsWith('【私】')) return 'private';
  if (isSystem(line)) return 'system';
  return undefined;
}

export function ChatPanel({ lines }: { readonly lines: readonly string[] }) {
  const driver = useDriver();
  const ui = useUi();
  const [channel, setChannel] = useState(ui.whisperTo !== '' ? PRIVATE : NEAR);
  const [to, setTo] = useState(ui.whisperTo);
  const [text, setText] = useState('');
  const end = useRef<HTMLLIElement>(null);
  useEffect(() => {
    end.current?.scrollIntoView?.({ block: 'end' });
  }, [lines]);
  useEffect(() => {
    if (ui.whisperTo === '') return;
    setChannel(PRIVATE);
    setTo(ui.whisperTo);
  }, [ui.whisperTo]);
  return (
    <Stack gap="xs">
      {lines.length === 0 ? (
        <Text c="dimmed">{t('还没有消息')}</Text>
      ) : (
        <ul className="xl-chat-log" aria-live="polite" aria-label={t("聊天记录")}>
          {lines.map((line, index) => (
            <li key={`${index}-${line}`} data-kind={kind(line)}>
              {line}
            </li>
          ))}
          <li ref={end} aria-hidden />
        </ul>
      )}
      <form
        className="xl-chat-composer"
        onSubmit={(event) => {
          event.preventDefault();
          if (text.trim() === '') return;
          driver.sendChat(channel, text, channel === PRIVATE ? to : '');
          setText('');
        }}
      >
        <Stack gap={6}>
          <Group gap="xs" wrap="nowrap">
            <NativeSelect
              aria-label={t("频道")}
              name="chat-channel"
              value={String(channel)}
              onChange={(event) => setChannel(Number(event.currentTarget.value))}
              data={CHANNELS.map((name, index) => ({ value: String(index), label: t(name) }))}
            />
            {channel === PRIVATE && (
              <TextInput
                className="xl-row-main"
                aria-label={t("对方")}
                placeholder={t("对方名字")}
                name="chat-to"
                value={to}
                onChange={(event) => setTo(event.currentTarget.value)}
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
              onChange={(event) => setText(truncateChatText(event.currentTarget.value))}
            />
            <Button type="submit">{t('发送')}</Button>
          </Group>
        </Stack>
      </form>
    </Stack>
  );
}
