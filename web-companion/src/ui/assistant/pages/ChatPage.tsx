// 自动聊天: switch, channel, interval and the sentences said in turn.
import { Card, NativeSelect, Stack, Switch } from '@mantine/core';
import type { AssistantConfig } from '../../../app/social_model';
import { useDriver } from '../../store/driver_context';
import { CommitText, IntField } from '../fields';
import { t } from '../../../app/i18n';

export function ChatPage({ config }: { readonly config: AssistantConfig }) {
  const actions = useDriver().assistantConfig;
  const p = config.pages;
  const off = !config.editable;
  const set = (patch: Partial<{ enabled: boolean; channel: number; interval: number; lines: string }>) =>
    actions.chat(patch.enabled ?? p.chatEnabled, patch.channel ?? p.chatChannel, patch.interval ?? p.chatInterval, patch.lines ?? p.chatLines);
  return (
    <Card withBorder radius="md" padding="sm">
      <Stack gap="xs">
        <Switch label={t("自动聊天")} checked={p.chatEnabled} disabled={off} onChange={(event) => set({ enabled: event.currentTarget.checked })} />
        <NativeSelect
          label={t("频道")}
          value={String(p.chatChannel)}
          disabled={off}
          onChange={(event) => set({ channel: Number(event.currentTarget.value) })}
          data={p.chatChannels.map((name, index) => ({ value: String(index), label: name }))}
        />
        <IntField label={t("间隔")} suffix={t("秒")} min={0} value={p.chatInterval} disabled={off} onCommit={(interval) => set({ interval })} />
        <CommitText multiline label={t("聊天内容（每行一句，轮流发送）")} value={p.chatLines} disabled={off} onCommit={(lines) => set({ lines })} />
      </Stack>
    </Card>
  );
}
