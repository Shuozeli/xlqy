// Navigation progress under the status bar: 正在前往 … / 路线 / 停止.
import { Button, Group, Paper, Progress, Text } from '@mantine/core';
import { useEffect, useState } from 'react';
import type { Navigation } from '../../app/play_model';

/** How long a finished walk's result (已到达 / 无法到达 …) stays in the header. */
export const RESULT_LINGER_MS = 6000;

/** Show while walking; afterwards keep the result briefly (it is also toasted). */
function useVisible(nav: Navigation): boolean {
  const walking = nav.active || nav.route.length > 0;
  const [lingering, setLingering] = useState(false);
  useEffect(() => {
    if (walking || nav.status === '') {
      setLingering(false);
      return;
    }
    setLingering(true);
    const timer = setTimeout(() => setLingering(false), RESULT_LINGER_MS);
    return () => clearTimeout(timer);
  }, [walking, nav.status]);
  return walking || lingering;
}
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

export function NavProgress({ nav }: { readonly nav: Navigation }) {
  const driver = useDriver();
  const visible = useVisible(nav);
  if (!visible) return null;
  return (
    <Paper withBorder p="xs" mt="xs" radius="md" role="status" aria-label={t("导航进度")}>
      <Group justify="space-between" gap="xs" wrap="nowrap">
        <div className="xl-row-main">
          <Text size="sm" data-nav-status>
            {nav.status || t('正在规划路线…')}
          </Text>
          {nav.route.length > 0 && (
            <Text size="xs" c="dimmed">
              {tf('路线：${route}', [[nav.map, ...nav.route].join(' → ')])}
            </Text>
          )}
        </div>
        {nav.active && (
          <Button size="xs" variant="light" color="red" onClick={() => driver.stopTravel()}>
            {t('停止')}
          </Button>
        )}
      </Group>
      {nav.active && <Progress value={100} striped animated size="xs" mt={6} aria-hidden />}
    </Paper>
  );
}
