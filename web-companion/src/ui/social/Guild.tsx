// 帮派: info, 帮众 (tap 管理 for rank/title/kick/transfer), 公告, 帮费, 退出.
// Permissions are checked by the server; irreversible actions ask first.
import { Badge, Button, Card, Drawer, Group, Stack, Table, Text } from '@mantine/core';
import { useState } from 'react';
import type { Guild as GuildModel, Person } from '../../app/social_model';
import { useDialogs } from '../feedback/dialogs';
import { useDriver } from '../store/driver_context';
import { presenceColor } from './Friends';
import { NameForm } from './NameForm';
import { t, tf } from '../../app/i18n';

function MemberActions({ member, index, onDone }: { readonly member: Person; readonly index: number; readonly onDone: () => void }) {
  const driver = useDriver();
  const dialogs = useDialogs();
  const social = driver.social;
  const text = (title: string, label: string, act: (value: string) => void) => async () => {
    const value = await dialogs.prompt({ title, label });
    if (value !== null) {
      act(value);
      onDone();
    }
  };
  const serious = (title: string, act: (reason: string) => void) => async () => {
    const reason = await dialogs.prompt({ title, label: t('原因') });
    if (reason === null) return;
    if (await dialogs.confirm({ title, message: tf('确定对 ${member.name} ${title}？', [member.name, title]), confirmLabel: title, danger: true })) {
      act(reason);
      onDone();
    }
  };
  return (
    <Stack gap="xs">
      <Button variant="light" onClick={text(t('任命职位'), tf('${member.name} 的职位', [member.name]), (rank) => social.guildAssignRank(index, rank))}>
        {t('任命职位')}
      </Button>
      <Button variant="light" onClick={text(t('修改称号'), tf('${member.name} 的称号', [member.name]), (title) => social.guildAssignTitle(index, title))}>
        {t('修改称号')}
      </Button>
      <Button variant="light" color="red" onClick={serious(t('开除帮众'), (reason) => social.guildKick(index, reason))}>
        {t('开除帮众')}
      </Button>
      <Button variant="light" color="orange" onClick={serious(t('帮主传位'), (reason) => social.guildTransferMaster(index, reason))}>
        {t('帮主传位')}
      </Button>
    </Stack>
  );
}

function GuildActions() {
  const driver = useDriver();
  const dialogs = useDialogs();
  const social = driver.social;
  return (
    <Group gap="xs">
      <Button
        variant="light"
        onClick={async () => {
          const notice = await dialogs.prompt({ title: t('发布公告'), label: t('公告内容') });
          if (notice !== null) social.guildPublishNotice(notice);
        }}
      >
        {t('发布公告')}
      </Button>
      <Button
        variant="light"
        onClick={async () => {
          const gold = Number(await dialogs.prompt({ title: t('交纳帮费'), label: t('金额'), kind: 'number', min: 1 }));
          if (gold > 0 && (await dialogs.confirm({ title: t('交纳帮费'), message: tf('确定交纳 ${gold} 金？', [gold]), confirmLabel: t('交纳') }))) {
            social.guildDonate(gold);
          }
        }}
      >
        {t('交纳帮费')}
      </Button>
      <Button
        variant="light"
        color="red"
        onClick={async () => {
          const reason = await dialogs.prompt({ title: t('退出帮派'), label: t('退出原因') });
          if (reason === null) return;
          if (await dialogs.confirm({ title: t('退出帮派'), message: t('确定退出帮派？'), confirmLabel: t('退出'), danger: true })) {
            social.guildLeave(reason);
          }
        }}
      >
        {t('退出帮派')}
      </Button>
    </Group>
  );
}

export function Guild({ guild }: { readonly guild: GuildModel }) {
  const driver = useDriver();
  const dialogs = useDialogs();
  const [managing, setManaging] = useState<number | null>(null);
  if (!guild.joined) return <Text c="dimmed">{t('还没有加入帮派')}</Text>;
  const member = managing === null ? undefined : guild.members[managing];
  return (
    <Stack>
      <Card withBorder radius="md" padding="sm">
        <Text fw={600}>{tf('帮派 · ${guild.name}', [guild.name])}</Text>
        <Table withRowBorders={false} verticalSpacing={2}>
          <Table.Tbody>
            {guild.info.map((row) => (
              <Table.Tr key={row.label}>
                <Table.Th fw={400} c="dimmed">
                  {row.label}
                </Table.Th>
                <Table.Td>{row.value}</Table.Td>
              </Table.Tr>
            ))}
          </Table.Tbody>
        </Table>
      </Card>
      <Card withBorder radius="md" padding="sm">
        <Text fw={600}>{tf('帮众（${guild.members.length}）', [guild.members.length])}</Text>
        <ul className="xl-rows">
          {guild.members.map((person, index) => (
            <li key={person.name}>
              <div className="xl-row-main">
                <Text size="sm">
                  {tf('${person.name} ${person.level}级 ${person.note}', [person.name, person.level, person.note])}
                </Text>
                <Badge size="xs" variant="light" color={presenceColor(person.presence)}>
                  {person.presence}
                </Badge>
              </div>
              <Button size="compact-sm" variant="subtle" onClick={() => setManaging(index)}>
                {t('管理')}
              </Button>
            </li>
          ))}
        </ul>
      </Card>
      <Card withBorder radius="md" padding="sm">
        <Text fw={600}>{t('公告')}</Text>
        {guild.notices.length === 0 ? (
          <Text size="sm" c="dimmed">
            {t('没有公告')}
          </Text>
        ) : (
          <ul className="xl-rows">
            {guild.notices.map((notice, index) => (
              <li key={`${index}-${notice}`}>
                <Text size="sm" className="xl-row-main xl-pre">
                  {notice}
                </Text>
                <Button
                  size="compact-sm"
                  variant="subtle"
                  color="red"
                  onClick={async () => {
                    if (await dialogs.confirm({ title: t('删除公告'), message: t('确定删除这条公告？'), confirmLabel: t('删除'), danger: true })) {
                      driver.social.guildDeleteNotice(index);
                    }
                  }}
                >
                  {t('删除')}
                </Button>
              </li>
            ))}
          </ul>
        )}
      </Card>
      <GuildActions />
      <NameForm label={t("邀请入帮")} button={t("邀请")} name="guild-invite" onSubmit={(name) => driver.social.guildInvite(name)} />
      <Drawer opened={member !== undefined} onClose={() => setManaging(null)} position="bottom" size="auto" title={member?.name} zIndex={200}>
        {member && managing !== null && <MemberActions member={member} index={managing} onDone={() => setManaging(null)} />}
      </Drawer>
    </Stack>
  );
}
