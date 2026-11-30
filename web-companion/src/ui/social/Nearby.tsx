// 附近玩家: 交易 / 组队 / 加为好友 / 私聊.
import { Button, Group, Text } from '@mantine/core';
import type { Person } from '../../app/social_model';
import { useUi } from '../shell/ui_state';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

export function Nearby({ players }: { readonly players: readonly Person[] }) {
  const driver = useDriver();
  const ui = useUi();
  if (players.length === 0) return <Text c="dimmed">{t('附近没有其他玩家')}</Text>;
  return (
    <ul className="xl-rows" aria-label={t("附近玩家")}>
      {players.map((player, index) => (
        <li key={player.name}>
          <Text size="sm" className="xl-row-main" truncate>
            {tf('${player.name} ${player.level}级 ${player.note}', [player.name, player.level, player.note])}
          </Text>
          <Group gap={4} wrap="nowrap">
            <Button size="compact-sm" variant="light" onClick={() => driver.social.tradeRequest(index)}>
              {t('交易')}
            </Button>
            <Button size="compact-sm" variant="light" onClick={() => driver.social.teamInvite(player.name)}>
              {t('组队')}
            </Button>
            <Button size="compact-sm" variant="light" onClick={() => driver.social.friendAdd(player.name)}>
              {t('加好友')}
            </Button>
            <Button size="compact-sm" variant="subtle" onClick={() => ui.whisper(player.name)}>
              {t('私聊')}
            </Button>
          </Group>
        </li>
      ))}
    </ul>
  );
}
