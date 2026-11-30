// Pending 好友/队伍/帮派/交易 requests as a pop-up: 同意 / 拒绝 (or 稍后, which
// leaves the request in the 社交 page).
import { Button, Group, Modal, Stack, Text } from '@mantine/core';
import { useState } from 'react';
import type { SocialActions } from '../../app/actions';
import type { Social } from '../../app/social_model';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

export interface Invite {
  readonly key: string;
  readonly title: string;
  readonly message: string;
  readonly decide: (social: SocialActions, accept: boolean) => void;
}

export function pendingInvites(social: Social): readonly Invite[] {
  const out: Invite[] = [];
  if (social.friendRequest !== '') {
    out.push({
      key: `friend:${social.friendRequest}`,
      title: t('好友请求'),
      message: tf('${social.friendRequest} 请求加你为好友', [social.friendRequest]),
      decide: (s, ok) => s.friendDecision(ok),
    });
  }
  if (social.team.invitation !== '') {
    out.push({
      key: `team:${social.team.invitation}`,
      title: t('组队邀请'),
      message: tf('${social.team.invitation} 邀请你加入队伍', [social.team.invitation]),
      decide: (s, ok) => s.teamDecision(ok),
    });
  }
  if (social.team.application !== '') {
    out.push({
      key: `team-apply:${social.team.application}`,
      title: t('入队申请'),
      message: tf('${social.team.application} 申请加入队伍', [social.team.application]),
      decide: (s, ok) => s.teamApplicationDecision(ok),
    });
  }
  if (social.guild.invitation !== '') {
    out.push({
      key: `guild:${social.guild.invitation}`,
      title: t('帮派邀请'),
      message: tf('${social.guild.invitation} 邀请你入帮', [social.guild.invitation]),
      decide: (s, ok) => s.guildInvitationDecision(ok),
    });
  }
  social.guild.applications.forEach((name, index) => {
    out.push({
      key: `guild-apply:${name}`,
      title: t('入帮申请'),
      message: tf('${name} 申请加入帮派', [name]),
      decide: (s, ok) => s.guildApplicationDecision(index, ok),
    });
  });
  if (social.trade.invitation !== '') {
    out.push({
      key: `trade:${social.trade.invitation}`,
      title: t('交易请求'),
      message: tf('${social.trade.invitation} 请求与你交易', [social.trade.invitation]),
      decide: (s, ok) => s.tradeDecision(ok),
    });
  }
  return out;
}

export function InvitePrompt({ social }: { readonly social: Social }) {
  const driver = useDriver();
  const [later, setLater] = useState<ReadonlySet<string>>(new Set());
  const invite = pendingInvites(social).find((entry) => !later.has(entry.key));
  const postpone = () => invite && setLater(new Set([...later, invite.key]));
  return (
    <Modal opened={invite !== undefined} onClose={postpone} title={invite?.title} centered zIndex={300}>
      {invite && (
        <Stack>
          <Text>{invite.message}</Text>
          <Group justify="space-between">
            <Button variant="subtle" color="gray" onClick={postpone}>
              {t('稍后')}
            </Button>
            <Group gap="xs">
              <Button variant="default" onClick={() => invite.decide(driver.social, false)}>
                {t('拒绝')}
              </Button>
              <Button onClick={() => invite.decide(driver.social, true)}>{t('同意')}</Button>
            </Group>
          </Group>
        </Stack>
      )}
    </Modal>
  );
}
