import { Button, Card, Group, NativeSelect, Stack, Text, TextInput } from '@mantine/core';
import { useState } from 'react';
import type { GuideMap } from '../../app/play_model';
import { t } from '../../app/i18n';
import { useDriver } from '../store/driver_context';

export function MapGuide({ maps }: { readonly maps: readonly GuideMap[] }) {
  const driver = useDriver();
  const [open, setOpen] = useState(false);
  const [track, setTrack] = useState('');
  const [query, setQuery] = useState('');
  const statuses = [t('轻松割草'), t('黄金推荐'), t('越级高压'), t('极度危险')];
  const tracks = [t('城镇'), t('华东挂机'), t('华中手打'), t('秘境宝洞')];
  const keyword = query.trim().toLowerCase();
  const rows = maps.filter((row) =>
    (track === '' || String(row.track) === track) &&
    (row.label.toLowerCase().includes(keyword) || row.name.includes(keyword)),
  );
  return (
    <Card withBorder radius="md" padding="sm">
      <Group grow>
        <Button variant="light" aria-expanded={open} onClick={() => {
          if (!open) driver.refreshGuide();
          setOpen(!open);
        }}>
          {t('战力找图 · 土地卷轴')}
        </Button>
        {open && <Button variant="subtle" onClick={() => driver.refreshGuide()}>{t('刷新')}</Button>}
      </Group>
      {open && (
        <Stack gap="xs" mt="sm">
          <Group grow gap="xs">
            <NativeSelect
              aria-label={t('地图分类')}
              value={track}
              onChange={(event) => setTrack(event.currentTarget.value)}
              data={[{ value: '', label: t('全部地图') },
                ...tracks.map((label, i) => ({ value: String(i), label }))]}
            />
            <TextInput aria-label={t('搜索地图')} placeholder={t('搜索地图')} value={query}
              onChange={(event) => setQuery(event.currentTarget.value)} />
          </Group>
          {rows.length === 0 && <Text size="sm" c="dimmed">
            {maps.length === 0 ? t('暂无地图数据，请刷新') : t('未找到匹配的地图')}
          </Text>}
          <ul className="xl-rows" data-list="guide">
            {rows.map((row) => (
              <li key={row.name}>
                <span className="xl-row-main">
                  <Text fw={600} size="sm">{row.label} · {tracks[row.track]}</Text>
                  <Text size="xs" c={row.status >= 2 ? 'orange' : 'dimmed'}>
                    {t('推荐战力')} {row.range} · {statuses[row.status]}
                  </Text>
                </span>
                {row.selectable ? (
                  <Button size="compact-sm" variant="light" onClick={() => driver.landTravel(row.name)}>
                    {t('传送')}
                  </Button>
                ) : <Text size="xs" c="dimmed">{t('不可直传')}</Text>}
              </li>
            ))}
          </ul>
        </Stack>
      )}
    </Card>
  );
}
