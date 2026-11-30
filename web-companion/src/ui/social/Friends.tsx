// 好友: presence (客户端在线/网页端在线), 私聊, 删除 (confirmed), 添加.
import { Badge, Button, Group, Stack, Text } from '@mantine/core';
import type { FriendRow } from '../../app/view_model';
import { useDialogs } from '../feedback/dialogs';
import { useUi } from '../shell/ui_state';
import { useDriver } from '../store/driver_context';
import { NameForm } from './NameForm';
import { t, tf } from '../../app/i18n';

export function presenceColor(presence: string): string {
  if (presence === t('网页端在线')) return 'green';
  if (presence === t('离线') || presence === '') return 'gray';
  return 'blue';
}

export function Friends({ friends }: { readonly friends: readonly FriendRow[] }) {
  const driver = useDriver();
  const dialogs = useDialogs();
  const ui = useUi();
  return (
    <Stack>
      {friends.length === 0 ? (
        <Text c="dimmed">{t('还没有好友')}</Text>
      ) : (
        <ul className="xl-rows" aria-label={t("好友")}>
          {friends.map((friend) => (
            <li key={friend.name}>
              <Group gap="xs" className="xl-row-main" wrap="nowrap">
                <Text size="sm" truncate>
                  {friend.name}
                </Text>
                <Badge size="sm" variant="light" color={presenceColor(friend.presence)}>
                  {friend.presence}
                </Badge>
              </Group>
              <Group gap={4} wrap="nowrap">
                <Button size="compact-sm" variant="light" onClick={() => ui.whisper(friend.name)}>
                  {t('私聊')}
                </Button>
                <Button
                  size="compact-sm"
                  variant="subtle"
                  color="red"
                  onClick={async () => {
                    const ok = await dialogs.confirm({
                      title: t('删除好友'),
                      message: tf('确定删除好友 ${friend.name}？', [friend.name]),
                      confirmLabel: t('删除'),
                      danger: true,
                    });
                    if (ok) driver.social.friendRemove(friend.name);
                  }}
                >
                  {t('删除')}
                </Button>
              </Group>
            </li>
          ))}
        </ul>
      )}
      <NameForm label={t("添加好友")} button={t("添加")} name="friend-add" onSubmit={(name) => driver.social.friendAdd(name)} />
    </Stack>
  );
}
