// 日志 tab: this character's server-kept event log (newest first, at most the
// latest 1,000), category chips, and older pages on scroll (加载更多 as the
// fallback). The list flows with the page so phones scroll it normally.
import { Button, Group, Loader, Stack, Text } from '@mantine/core';
import { useEffect, useRef } from 'react';
import type { Log } from '../../app/play_model';
import { ItemIcon } from '../icon/ItemIcon';
import { useDriver } from '../store/driver_context';
import { logTime } from './log_time';
import { t } from '../../app/i18n';

/** Ask for the next older page when the end of the list comes into view. */
function useLoadOnScroll(log: Log, loadMore: () => void) {
  const end = useRef<HTMLDivElement>(null);
  const ready = log.hasMore && !log.loading && log.entries.length > 0;
  useEffect(() => {
    const node = end.current;
    if (!node || !ready || typeof IntersectionObserver === 'undefined') return;
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) loadMore();
      },
      { rootMargin: '240px' },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [ready, loadMore, log.entries.length]);
  return end;
}

export function LogPanel({ log }: { readonly log: Log }) {
  const driver = useDriver();
  useEffect(() => {
    driver.logOpen();
  }, [driver]);
  const end = useLoadOnScroll(log, () => driver.logMore());
  const empty = log.entries.length === 0;
  return (
    <Stack gap="xs">
      <Group gap={6} role="group" aria-label={t("日志分类")}>
        {log.filters.map((label, value) => (
          <Button
            key={label}
            size="compact-sm"
            radius="xl"
            variant={value === log.filter ? 'filled' : 'light'}
            aria-pressed={value === log.filter}
            onClick={() => driver.logFilter(value)}
          >
            {label}
          </Button>
        ))}
      </Group>
      {empty && log.loading && <Loader size="sm" aria-label={t("正在读取日志")} />}
      {empty && !log.loading && <Text c="dimmed">{t('还没有日志')}</Text>}
      {!empty && (
        <ul className="xl-log" aria-label={t("日志")}>
          {log.entries.map((entry) => (
            <li key={entry.seq} className="xl-log-row" data-category={entry.category}>
              {entry.iconId !== '' ? (
                <ItemIcon iconId={entry.iconId} name={entry.text} />
              ) : (
                <span className="xl-log-dot" aria-hidden />
              )}
              <div className="xl-row-main">
                <div className="xl-log-text">{entry.text}</div>
                <Text size="xs" c="dimmed">
                  <time dateTime={new Date(entry.at * 1000).toISOString()}>{logTime(entry.at)}</time> · {entry.category}
                </Text>
              </div>
            </li>
          ))}
        </ul>
      )}
      <div ref={end} aria-hidden />
      {!empty && log.hasMore && (
        <Button variant="subtle" loading={log.loading} onClick={() => driver.logMore()}>
          {t('加载更多')}
        </Button>
      )}
      {!empty && !log.hasMore && (
        <Text size="xs" c="dimmed" className="xl-log-end">
          {t('没有更早的日志了（只保留最近1000条）')}
        </Text>
      )}
    </Stack>
  );
}
