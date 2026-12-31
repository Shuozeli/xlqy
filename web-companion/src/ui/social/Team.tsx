// 队伍: members with presence, leader actions, 离开 (confirmed), 邀请入队.
import { Button, Group, Stack, Text } from '@mantine/core';
import type { Team as TeamModel } from '../../app/social_model';
import { useDialogs } from '../feedback/dialogs';
import { useDriver } from '../store/driver_context';
import { NameForm } from './NameForm';
import { t, tf } from '../../app/i18n';

export function Team({ team }: { readonly team: TeamModel }) {
  const driver = useDriver();
  const dialogs = useDialogs();
  const social = driver.social;
  const ask = async (title: string, message: string, act: () => void) => {
    if (await dialogs.confirm({ title, message, confirmLabel: title, danger: true })) act();
  };
  return (
    <Stack>
      {team.inTeam ? (
        <>
          <ul className="xl-rows" aria-label={t("队员")}>
            {team.members.map((member, index) => (
              <li key={member.name}>
                <Text size="sm" className="xl-row-main" c={member.presence === t('离线') ? 'dimmed' : undefined}>
                  {tf('${member.name} ${member.level}级：${member.presence}', [member.name, member.level, member.presence])}
                  {member.note !== '' && `（${member.note}）`}
                </Text>
                {team.isLeader && member.note === '' && (
                  <Group gap={4} wrap="nowrap">
                    <Button
                      size="compact-sm"
                      variant="subtle"
                      color="red"
                      onClick={() => ask(t('请离'), tf('确定请 ${member.name} 离开队伍？', [member.name]), () => social.teamKick(index))}
                    >
                      {t('请离')}
                    </Button>
                    <Button
                      size="compact-sm"
                      variant="subtle"
                      onClick={() => ask(t('转交队长'), tf('确定把队长转交给 ${member.name}？', [member.name]), () => social.teamTransfer(index))}
                    >
                      {t('转交队长')}
                    </Button>
                  </Group>
                )}
              </li>
            ))}
          </ul>
          <Button variant="light" color="red" onClick={() => ask(t('离开队伍'), t('确定离开队伍？'), () => social.teamLeave())}>
            {t('离开队伍')}
          </Button>
        </>
      ) : (
        <Group justify="space-between">
          <Text c="dimmed">{t('还没有队伍')}</Text>
          <Button variant="light" onClick={() => social.teamCreate()}>
            {t('创建队伍')}
          </Button>
        </Group>
      )}
      <NameForm label={t("邀请入队")} button={t("邀请")} name="team-invite" onSubmit={(name) => social.teamInvite(name)} />
    </Stack>
  );
}
