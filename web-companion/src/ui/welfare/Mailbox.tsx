import { Button, Card, Group, Stack, Text } from '@mantine/core';
import { useState } from 'react';
import { useDriver } from '../store/driver_context';
import type { Play } from '../../app/play_model';
import { t } from '../../app/i18n';

export function Mailbox({ box }: { readonly box: Play['mailbox'] }) {
  const driver = useDriver();
  const [open, setOpen] = useState(false);
  return (
    <Card withBorder mb="sm" padding="sm">
      <Group justify="space-between">
        <Button variant="light" aria-expanded={open} onClick={() => {
          if (!open) driver.mailbox('open');
          setOpen(!open);
        }}>{t('邮箱')} · {t('未读')} {box.unread} · {t('待领取')} {box.unclaimed}</Button>
        {box.unclaimed > 0 && <Button disabled={box.pending} onClick={() => driver.mailbox('claim_all')}>{t('一键领取')}</Button>}
      </Group>
      {box.message && <Text role="status">{box.message}</Text>}
      {open && <Stack gap="xs" mt="xs">
        {!box.loaded && <Text>{t('正在读取邮件…')}</Text>}
        {box.loaded && !box.rows.length && <Text>{t('暂无邮件')}</Text>}
        {box.rows.map((mail) => (
          <details key={mail.id} onToggle={(e) => {
            if (e.currentTarget.open && !mail.read && !box.pending) driver.mailbox('read', mail.id);
          }}>
            <summary>{mail.read ? '' : '● '}{mail.title} · {mail.sender}</summary>
            <Text className="xl-pre">{mail.body}</Text>
            <Text size="sm">{mail.rewards}</Text>
            {mail.claimable && <Button disabled={box.pending}
              onClick={() => driver.mailbox('claim', mail.id)}>{t('领取附件')}</Button>}
          </details>
        ))}
      </Stack>}
    </Card>
  );
}
