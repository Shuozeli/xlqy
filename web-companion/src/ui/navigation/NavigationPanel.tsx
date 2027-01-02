// 导航 tab: 附近NPC (对话), 传送点, 本地图NPC and 其他地图 (前往 / 前往并对话).
// The shared planner walks there; progress shows under the status bar.
import { Button, Card, Group, NativeSelect, Stack, Text, TextInput, Title } from '@mantine/core';
import { MapGuide } from './MapGuide';
import { IconSearch } from '@tabler/icons-react';
import { useState, type ReactNode } from 'react';
import type { NavTarget, Navigation } from '../../app/play_model';
import { useDriver } from '../store/driver_context';
import { t, tf } from '../../app/i18n';

const COLLAPSED_ROWS = 10;

function TargetRows({
  rows,
  empty,
  list,
  actions,
}: {
  readonly rows: readonly NavTarget[];
  readonly empty: string;
  readonly list: string;
  readonly actions: (index: number) => ReactNode;
}) {
  const [query, setQuery] = useState('');
  const [all, setAll] = useState(false);
  if (rows.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {empty}
      </Text>
    );
  }
  const indexed = rows.map((row, index) => ({ row, index }));
  const matches = query === '' ? indexed : indexed.filter(({ row }) => row.name.includes(query.trim()));
  const shown = all || query !== '' ? matches : matches.slice(0, COLLAPSED_ROWS);
  return (
    <Stack gap="xs">
      {(rows.length > COLLAPSED_ROWS || query !== '') && (
        <TextInput
          size="xs"
          placeholder={t("搜索名字")}
          aria-label={t("搜索名字")}
          leftSection={<IconSearch size={14} />}
          value={query}
          onChange={(event) => setQuery(event.currentTarget.value)}
        />
      )}
      <ul className="xl-rows" data-list={list}>
        {shown.map(({ row, index }) => (
          <li key={`${row.name}-${index}`}>
            <span className="xl-row-main">
              {row.mark !== '' && (
                <Text span fw={700} c="yellow.5" aria-label={t("任务标志")} mr={4}>
                  {row.mark}
                </Text>
              )}
              {row.name}{' '}
              <Text span size="xs" c="dimmed">
                ({row.where})
              </Text>
            </span>
            <Group gap={4} wrap="nowrap">
              {actions(index)}
            </Group>
          </li>
        ))}
      </ul>
      {!all && query === '' && matches.length > COLLAPSED_ROWS && (
        <Button size="xs" variant="subtle" onClick={() => setAll(true)}>
          {tf('显示全部（${matches.length}）', [matches.length])}
        </Button>
      )}
    </Stack>
  );
}

function Section({ title, children }: { readonly title: string; readonly children: ReactNode }) {
  return (
    <Card withBorder radius="md" padding="sm">
      <Text fw={600} mb="xs">
        {title}
      </Text>
      {children}
    </Card>
  );
}

function GoButtons({ go }: { readonly go: (talk: boolean) => void }) {
  return (
    <>
      <Button size="compact-sm" variant="light" onClick={() => go(false)}>
        {t('前往')}
      </Button>
      <Button size="compact-sm" onClick={() => go(true)}>
        {t('前往并对话')}
      </Button>
    </>
  );
}

export function NavigationPanel({ nav }: { readonly nav: Navigation }) {
  const driver = useDriver();
  const others = nav.maps.filter((map) => map !== nav.map);
  return (
    <Stack>
      {driver.mapFailed && (
        <Button color="red" variant="light" onClick={() => driver.retryMap()}>{t('地图读取失败，点击重试')}</Button>
      )}
      <Title order={4}>{tf('导航 · ${nav.map}', [nav.map])}</Title>
      <MapGuide maps={nav.guide} />
      <Section title={tf('附近NPC（${nav.nearby.length}）', [nav.nearby.length])}>
        <TargetRows
          rows={nav.nearby}
          list="nearby"
          empty={t("附近没有可以对话的NPC")}
          actions={(index) => (
            <Button size="compact-sm" onClick={() => driver.talkToNearby(index)}>
              {t('对话')}
            </Button>
          )}
        />
      </Section>
      <Section title={tf('传送点（${nav.portals.length}）', [nav.portals.length])}>
        <TargetRows
          rows={nav.portals}
          list="portals"
          empty={t("本地图没有传送点")}
          actions={(index) => (
            <Button size="compact-sm" variant="light" onClick={() => driver.travelToPortal(index)}>
              {t('前往')}
            </Button>
          )}
        />
      </Section>
      <Section title={tf('本地图NPC（${nav.mapNpcs.length}）', [nav.mapNpcs.length])}>
        <TargetRows
          rows={nav.mapNpcs}
          list="map-npcs"
          empty={nav.mapLoaded ? t('本地图没有NPC') : t('正在读取地图……')}
          actions={(index) => <GoButtons go={(talk) => driver.travelToMapNpc(index, talk)} />}
        />
      </Section>
      <Section title={t("其他地图")}>
        <Stack gap="xs">
          <NativeSelect
            aria-label={t("其他地图")}
            name="browse-map"
            value={nav.browseMap}
            onChange={(event) => driver.browseMap(event.currentTarget.value)}
            data={[{ value: '', label: t('（选择地图）') }, ...others.map((map) => ({ value: map, label: map }))]}
          />
          {nav.browseMap !== '' &&
            (nav.browseLoaded ? (
              <TargetRows
                rows={nav.browseNpcs}
                list="browse"
                empty={t("这张地图没有NPC")}
                actions={(index) => <GoButtons go={(talk) => driver.travelToBrowseNpc(index, talk)} />}
              />
            ) : (
              <Text size="sm" c="dimmed">
                {t('正在读取地图……')}
              </Text>
            ))}
        </Stack>
      </Section>
    </Stack>
  );
}
