// 社交 tab: pending requests, then 好友 / 队伍 / 帮派 / 交易 / 附近.
import { Alert, Button, Group, SegmentedControl, Stack, Text } from '@mantine/core';
import type { Play } from '../../app/play_model';
import type { Sheet } from '../../app/view_model';
import { pendingInvites } from '../overlays/InvitePrompt';
import { useUi, type SocialSection } from '../shell/ui_state';
import { useDriver } from '../store/driver_context';
import { Friends } from './Friends';
import { Guild } from './Guild';
import { Nearby } from './Nearby';
import { Team } from './Team';
import { Trade } from './Trade';
import { t } from '../../app/i18n';

const SECTIONS: ReadonlyArray<{ value: SocialSection; label: string }> = [
  { value: 'friends', label: '好友' },
  { value: 'team', label: '队伍' },
  { value: 'guild', label: '帮派' },
  { value: 'trade', label: '交易' },
  { value: 'nearby', label: '附近' },
];

function Pending({ play }: { readonly play: Play }) {
  const driver = useDriver();
  const invites = pendingInvites(play.social);
  if (invites.length === 0) return null;
  return (
    <Stack gap="xs">
      {invites.map((invite) => (
        <Alert key={invite.key} variant="light" title={invite.title} role="alert">
          <Group justify="space-between">
            <Text size="sm">{invite.message}</Text>
            <Group gap="xs">
              <Button size="compact-sm" variant="default" onClick={() => invite.decide(driver.social, false)}>
                {t('拒绝')}
              </Button>
              <Button size="compact-sm" onClick={() => invite.decide(driver.social, true)}>
                {t('同意')}
              </Button>
            </Group>
          </Group>
        </Alert>
      ))}
    </Stack>
  );
}

export function SocialPanel({ sheet, play }: { readonly sheet: Sheet; readonly play: Play }) {
  const ui = useUi();
  const social = play.social;
  return (
    <Stack>
      <Pending play={play} />
      <SegmentedControl
        fullWidth
        value={ui.socialSection}
        onChange={(value) => ui.setSocialSection(value as SocialSection)}
        data={SECTIONS.map((section) => ({ value: section.value, label: t(section.label) }))}
        data-social-sections
      />
      {ui.socialSection === 'friends' && <Friends friends={sheet.friends} />}
      {ui.socialSection === 'team' && <Team team={social.team} />}
      {ui.socialSection === 'guild' && <Guild guild={social.guild} />}
      {ui.socialSection === 'trade' && <Trade trade={social.trade} />}
      {ui.socialSection === 'nearby' && <Nearby players={social.nearbyPlayers} />}
    </Stack>
  );
}
