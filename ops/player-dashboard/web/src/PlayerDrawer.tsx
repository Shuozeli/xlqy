// One character's history: what it is doing now, its 日志 (every entry the
// dashboard has seen, newest first, by category), its figures of the last
// days and its sessions. Reloads whenever the live report changes.
import { LineChart } from '@mantine/charts';
import {
  Alert,
  Badge,
  Button,
  Center,
  Chip,
  Drawer,
  Group,
  Loader,
  SimpleGrid,
  Stack,
  Table,
  Tabs,
  Text,
} from '@mantine/core';
import { IconAlertTriangle } from '@tabler/icons-react';
import { useEffect, useState } from 'react';
import {
  CATEGORIES,
  DOINGS,
  SESSION_ENDS,
  describeCharacter,
  formatAgo,
  formatDuration,
  formatNumber,
  formatSigned,
  formatTime,
} from './format';
import { ChatLineView, DataTable, EntryLine, Section, Stat } from './parts';
import { loadDetail, type LogEntryModel, type PlayerDetailModel, type ReportModel } from './report';

export interface PlayerTarget {
  account: string;
  name: string;
}

export function PlayerDrawer({
  report,
  target,
  nowMs,
  onClose,
}: {
  report: ReportModel;
  target: PlayerTarget | null;
  nowMs: number;
  onClose: () => void;
}) {
  return (
    <Drawer
      opened={target !== null}
      onClose={onClose}
      position="right"
      size="xl"
      title={target ? <Text fw={700}>{target.name}</Text> : null}
    >
      {target && <PlayerHistory key={`${target.account}/${target.name}`} report={report} target={target} nowMs={nowMs} />}
    </Drawer>
  );
}

export function PlayerHistory({ report, target, nowMs }: { report: ReportModel; target: PlayerTarget; nowMs: number }) {
  const [only, setOnly] = useState('');
  const [detail, setDetail] = useState<PlayerDetailModel | null>(null);
  const [older, setOlder] = useState<{ entries: LogEntryModel[]; next: number } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [loadingMore, setLoadingMore] = useState(false);

  // The first page, again whenever the live report says the history changed.
  useEffect(() => {
    const controller = new AbortController();
    loadDetail({ ...target, category: only }, controller.signal)
      .then((d) => {
        setDetail(d);
        setError(null);
      })
      .catch((e: unknown) => {
        if (!controller.signal.aborted) setError(e instanceof Error ? e.message : String(e));
      });
    return () => controller.abort();
    // Once older pages are open, a live reload would leave a gap before them.
  }, [target, only, older === null ? report.version : -1]);

  useEffect(() => setOlder(null), [target, only]);

  if (!detail) {
    return error ? (
      <Alert color="red" icon={<IconAlertTriangle size={18} />}>
        读取失败：{error}
      </Alert>
    ) : (
      <Center h={200}>
        <Loader />
      </Center>
    );
  }

  const tz = report.tzOffsetMinutes;
  const c = detail.character;
  const entries = [...detail.entries, ...(older?.entries ?? [])];
  const next = older ? older.next : detail.nextBeforeSeq;
  const loadMore = async () => {
    setLoadingMore(true);
    try {
      const page = await loadDetail({ ...target, category: only, before: next });
      setOlder({ entries: [...(older?.entries ?? []), ...page.entries], next: page.nextBeforeSeq });
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setLoadingMore(false);
    }
  };
  const online = detail.online;
  const doing = online ? DOINGS[online.doing] : null;
  const kills = detail.kills.reduce((sum, k) => sum + k.count, 0);
  const exp = detail.kills.reduce((sum, k) => sum + k.total, 0);

  return (
    <Stack gap="md">
      <Group gap="xs">
        <Text size="sm">{describeCharacter(c)}</Text>
        {online && doing ? (
          <Badge color={doing.color} variant="filled">
            在线 · {doing.label}
          </Badge>
        ) : (
          <Badge color="gray" variant="light">
            离线
          </Badge>
        )}
      </Group>
      {online && (
        <Text size="sm">
          {online.doingDetail || doing?.label}
          {online.sinceMs !== null && (
            <Text span size="xs" c="dimmed">
              ，{formatDuration(Math.max(0, nowMs - online.sinceMs))}
            </Text>
          )}
          <Text span size="xs" c="dimmed">
            {' '}
            · 已在线 {formatDuration(Math.max(0, nowMs - online.session.startMs))}
          </Text>
        </Text>
      )}
      {error && (
        <Alert color="red" icon={<IconAlertTriangle size={18} />}>
          读取失败：{error}
        </Alert>
      )}
      <Table withRowBorders={false} verticalSpacing={2}>
        <Table.Tbody>
          <Info label="账号" value={c.account} />
          <Info label="地图" value={c.x !== null && c.y !== null ? `${c.map}（${c.x}, ${c.y}）` : c.map || '—'} />
          <Info label="金钱" value={formatNumber(c.gold)} />
          <Info label="经验" value={formatNumber(c.exp)} />
          <Info label="帮派" value={c.guild || '—'} />
          <Info label="累计在线" value={c.onlineSecs === null ? '—' : formatDuration(c.onlineSecs * 1000)} />
          <Info label="存档" value={`${formatTime(c.savedMs, tz)}（${formatAgo(c.savedMs, nowMs)}）`} />
        </Table.Tbody>
      </Table>

      <Tabs defaultValue="log" keepMounted={false}>
        <Tabs.List>
          <Tabs.Tab value="log">日志</Tabs.Tab>
          <Tabs.Tab value="figures">{detail.windowDays} 天统计</Tabs.Tab>
          <Tabs.Tab value="sessions">上线记录（{detail.sessions.length}）</Tabs.Tab>
          <Tabs.Tab value="chat">聊天（{detail.chat.length}）</Tabs.Tab>
        </Tabs.List>

        <Tabs.Panel value="log" pt="md">
          <Chip.Group multiple={false} value={only || 'all'} onChange={(v) => setOnly(v === 'all' ? '' : v)}>
            <Group gap={6} mb="sm">
              <Chip value="all" size="xs">
                全部
              </Chip>
              {Object.entries(CATEGORIES).map(([name, cat]) => (
                <Chip key={name} value={name} size="xs" color={cat.color}>
                  {cat.label}
                </Chip>
              ))}
            </Group>
          </Chip.Group>
          {entries.length === 0 ? (
            <Text size="sm" c="dimmed">
              没有日志。
            </Text>
          ) : (
            <Stack gap={6}>
              {entries.map((e) => (
                <EntryLine key={`${e.seq}-${e.atMs}`} entry={e} tz={tz} withDay />
              ))}
            </Stack>
          )}
          {next > 0 && (
            <Button variant="light" size="xs" mt="sm" loading={loadingMore} onClick={() => void loadMore()}>
              加载更早的日志
            </Button>
          )}
        </Tabs.Panel>

        <Tabs.Panel value="figures" pt="md">
          <Stack gap="md">
            <SimpleGrid cols={{ base: 2, sm: 4 }}>
              <Stat label="在线" value={formatDuration(detail.play7dMs)} />
              <Stat label="击杀" value={formatNumber(kills)} />
              <Stat label="击杀经验" value={formatNumber(exp)} />
              <Stat label="金钱" value={formatSigned(detail.goldIn - detail.goldOut)} note={`+${formatNumber(detail.goldIn)} / -${formatNumber(detail.goldOut)}`} />
            </SimpleGrid>
            <Progress detail={detail} tz={tz} />
            <SimpleGrid cols={{ base: 1, sm: 2 }}>
              <Section title="击杀">
                <DataTable head={['怪物', '次数', '经验']} empty="没有击杀。">
                  {detail.kills.slice(0, 15).map((k) => (
                    <Table.Tr key={k.name}>
                      <Table.Td>{k.name}</Table.Td>
                      <Table.Td>{formatNumber(k.count)}</Table.Td>
                      <Table.Td>{formatNumber(k.total)}</Table.Td>
                    </Table.Tr>
                  ))}
                </DataTable>
              </Section>
              <Section title="得到的物品">
                <DataTable head={['物品', '数量']} empty="没有。">
                  {detail.items.slice(0, 15).map((i) => (
                    <Table.Tr key={i.name}>
                      <Table.Td>{i.name}</Table.Td>
                      <Table.Td>{formatNumber(i.count)}</Table.Td>
                    </Table.Tr>
                  ))}
                </DataTable>
              </Section>
            </SimpleGrid>
          </Stack>
        </Tabs.Panel>

        <Tabs.Panel value="chat" pt="md">
          {detail.chat.length === 0 ? (
            <Text size="sm" c="dimmed">
              没有聊天记录。
            </Text>
          ) : (
            <Stack gap={6}>
              {detail.chat.map((c) => (
                <ChatLineView key={`${c.atMs}-${c.character}-${c.channel}-${c.to}-${c.text}`} line={c} tz={tz} withDay />
              ))}
            </Stack>
          )}
        </Tabs.Panel>

        <Tabs.Panel value="sessions" pt="md">
          <DataTable head={['开始', '结束', '时长', '地图', '结束方式']} empty="最近 30 天没有上线。">
            {detail.sessions.map((s) => (
              <Table.Tr key={s.startMs}>
                <Table.Td>{formatTime(s.startMs, tz)}</Table.Td>
                <Table.Td>{s.endMs === null ? '在线中' : formatTime(s.endMs, tz)}</Table.Td>
                <Table.Td>{formatDuration((s.endMs ?? nowMs) - s.startMs)}</Table.Td>
                <Table.Td>{s.maps.join(' → ')}</Table.Td>
                <Table.Td c="dimmed">{SESSION_ENDS[s.end]}</Table.Td>
              </Table.Tr>
            ))}
          </DataTable>
        </Tabs.Panel>
      </Tabs>
    </Stack>
  );
}

function Info({ label, value }: { label: string; value: string }) {
  return (
    <Table.Tr>
      <Table.Td c="dimmed" w={80}>
        {label}
      </Table.Td>
      <Table.Td style={{ overflowWrap: 'anywhere' }}>{value}</Table.Td>
    </Table.Tr>
  );
}

/** Level and gold over the window, from the saves where they changed. */
function Progress({ detail, tz }: { detail: PlayerDetailModel; tz: number }) {
  const points = detail.trail.filter((p) => p.level !== null || p.gold !== null);
  if (points.length < 2) {
    return (
      <Text size="sm" c="dimmed">
        存档变化还不够多，画不出等级和金钱的走势。
      </Text>
    );
  }
  const data = points.map((p) => ({ time: formatTime(p.atMs, tz), 等级: p.level, 金钱: p.gold }));
  return (
    <SimpleGrid cols={{ base: 1, sm: 2 }}>
      <Section title="等级">
        <LineChart
          h={180}
          data={data}
          dataKey="time"
          series={[{ name: '等级', color: 'green.6' }]}
          curveType="stepAfter"
          withDots={false}
          xAxisProps={{ minTickGap: 40 }}
          yAxisProps={{ allowDecimals: false, domain: ['dataMin', 'dataMax'] }}
        />
      </Section>
      <Section title="金钱">
        <LineChart
          h={180}
          data={data}
          dataKey="time"
          series={[{ name: '金钱', color: 'yellow.6' }]}
          curveType="stepAfter"
          withDots={false}
          xAxisProps={{ minTickGap: 40 }}
          yAxisProps={{ domain: ['dataMin', 'dataMax'] }}
        />
      </Section>
    </SimpleGrid>
  );
}
