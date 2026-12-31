// Pending 好友/队伍/帮派/交易 requests as a pop-up: 同意 / 拒绝 (or 稍后, which
// leaves the request in the 社交 page).
import { Button, Group, Modal, Stack, Text } from '@mantine/core';
import { useEffect, useState } from 'react';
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

/** Every open request, one entry each, in the order of the lists. */
export function pendingInvites(social: Social): readonly Invite[] {
  const each = (
    names: readonly string[],
    kind: string,
    title: string,
    message: (name: string) => string,
    decide: (social: SocialActions, name: string, accept: boolean) => void,
  ): Invite[] =>
    names.map((name) => ({
      key: `${kind}:${name}`,
      title,
      message: message(name),
      decide: (s, ok) => decide(s, name, ok),
    }));
  return [
    ...each(social.friendRequests, 'friend', t('好友请求'),
      (name) => tf('${name} 请求加你为好友', [name]),
      (s, name, ok) => s.friendDecision(name, ok)),
    ...each(social.team.invitations, 'team', t('组队邀请'),
      (name) => tf('${name} 邀请你加入队伍', [name]),
      (s, name, ok) => s.teamDecision(name, ok)),
    ...each(social.team.applications, 'team-apply', t('入队申请'),
      (name) => tf('${name} 申请加入队伍', [name]),
      (s, name, ok) => s.teamApplicationDecision(name, ok)),
    ...each(social.guild.invitations, 'guild', t('帮派邀请'),
      (name) => tf('${name} 邀请你入帮', [name]),
      (s, name, ok) => s.guildInvitationDecision(name, ok)),
    ...each(social.guild.applications, 'guild-apply', t('入帮申请'),
      (name) => tf('${name} 申请加入帮派', [name]),
      (s, name, ok) => s.guildApplicationDecision(name, ok)),
    ...each(social.trade.invitations, 'trade', t('交易请求'),
      (name) => tf('${name} 请求与你交易', [name]),
      (s, name, ok) => s.tradeDecision(name, ok)),
  ];
}

export function InvitePrompt({ social }: { readonly social: Social }) {
  const driver = useDriver();
  const [later, setLater] = useState<ReadonlySet<string>>(new Set());
  const invites = pendingInvites(social);
  const invite = invites.find((entry) => !later.has(entry.key));
  // 稍后 holds for this request only, not for the next one of the same player.
  const open = invites.map((entry) => entry.key).join('\n');
  useEffect(() => {
    const keys = open.split('\n');
    setLater((kept) => new Set([...kept].filter((key) => keys.includes(key))));
  }, [open]);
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
