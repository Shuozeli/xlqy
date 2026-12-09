import { AreaChart, BarChart } from '@mantine/charts';
import {
  Alert,
  Badge,
  Button,
  Group,
  Paper,
  ScrollArea,
  SimpleGrid,
  Stack,
  Table,
  Tabs,
  Text,
  TextInput,
  Title,
} from '@mantine/core';
import { IconAlertTriangle, IconRefresh, IconSearch } from '@tabler/icons-react';
import { useState, type ReactNode } from 'react';
import {
  SESSION_ENDS,
  bucketConcurrency,
  describeCharacter,
  formatDay,
  formatDuration,
  formatTime,
  formatZone,
} from './format';
import type { ReportModel, SessionModel } from './report';

const HOUR_MS = 3_600_000;
const BUCKET_MS = 10 * 60_000;

export interface DashboardProps {
  report: ReportModel;
  /** The browser clock (ms), for "online for" and staleness. */
  nowMs: number;
  refreshing: boolean;
  loadError: string | null;
  onRefresh: () => void;
}

export function Dashboard({ report, nowMs, refreshing, loadError, onRefresh }: DashboardProps) {
  const tz = report.tzOffsetMinutes;
  const t = (ms: number | null, withYear = false) => formatTime(ms, tz, withYear);
  const status = report.status;
  const staleAfterMs = Math.max(3 * status.intervalSecs * 1000, 15 * 60_000);
  const stale = status.ingestOkMs === null || nowMs - status.ingestOkMs > staleAfterMs;

  return (
    <Stack gap="md">
      <Group justify="space-between" align="flex-start" wrap="wrap">
        <div>
          <Title order={2}>仙侣奇缘2 · 玩家活跃</Title>
          <Text size="sm" c="dimmed">
            日志取到 {t(status.ingestOkMs)} · 最新事件 {t(report.lastEventMs)} · 存档快照 {t(status.snapshotMs)} ·
            时间为 {formatZone(tz)}
          </Text>
        </div>
        <Button
          leftSection={<IconRefresh size={16} />}
          variant="light"
          loading={refreshing || status.collecting}
          onClick={onRefresh}
        >
          立即刷新
        </Button>
      </Group>

      {loadError && (
        <Alert color="red" icon={<IconAlertTriangle size={18} />} title="读取失败">
          {loadError}（显示的是上一次的数据）
        </Alert>
      )}
      {status.lastError && (
        <Alert color="orange" icon={<IconAlertTriangle size={18} />} title="上次采集失败">
          {status.lastError}
        </Alert>
      )}
      {stale && !status.lastError && (
        <Alert color="yellow" icon={<IconAlertTriangle size={18} />}>
          日志很久没有更新，“现在在线”可能不准。
        </Alert>
      )}

      <SimpleGrid cols={{ base: 2, sm: 3, lg: 5 }}>
        <Stat label="现在在线" value={report.online.length} />
        <Stat label="今天活跃账号" value={report.activeToday} note={`昨天 ${report.activeYesterday}`} />
        <Stat label="7 天活跃账号" value={report.active7d} />
        <Stat label="7 天新角色" value={report.newCharacters7d} note="有记录以来第一次进入游戏" />
        <Stat
          label="账号 / 角色"
          value={`${report.accountsTotal ?? '—'} / ${report.charactersTotal}`}
          note="存档里的总数"
        />
      </SimpleGrid>

      <Tabs defaultValue="overview" keepMounted={false}>
        <Tabs.List>
          <Tabs.Tab value="overview">概览</Tabs.Tab>
          <Tabs.Tab value="accounts">账号（{report.accounts.length}）</Tabs.Tab>
          <Tabs.Tab value="sessions">会话（{report.sessions.length}）</Tabs.Tab>
          <Tabs.Tab value="refusals">被拒绝的登录</Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="overview" pt="md">
          <Stack gap="md">
            <Online report={report} nowMs={nowMs} />
            <DailyCharts report={report} />
            <Concurrency report={report} />
          </Stack>
        </Tabs.Panel>
        <Tabs.Panel value="accounts" pt="md">
          <Accounts report={report} />
        </Tabs.Panel>
        <Tabs.Panel value="sessions" pt="md">
          <Sessions report={report} nowMs={nowMs} />
        </Tabs.Panel>
        <Tabs.Panel value="refusals" pt="md">
          <Refusals report={report} />
        </Tabs.Panel>
      </Tabs>

      <Text size="xs" c="dimmed">
        记录从 {t(report.historyStartMs, true)} 开始。账号 = 一个玩家。会话从角色进入游戏算到下线、断开或被新登录顶替；
        服务器重启时算到旧进程最后一条记录。数据只读地取自游戏服务器日志和存档，不含密码。
      </Text>
    </Stack>
  );
}

function Stat({ label, value, note }: { label: string; value: ReactNode; note?: string }) {
  return (
    <Paper withBorder p="md" radius="md">
      <Text size="xs" c="dimmed">
        {label}
      </Text>
      <Text fz={28} fw={700} style={{ fontVariantNumeric: 'tabular-nums' }}>
        {value}
      </Text>
      {note && (
        <Text size="xs" c="dimmed">
          {note}
        </Text>
      )}
    </Paper>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <Paper withBorder p="md" radius="md">
      <Title order={4} mb="sm">
        {title}
      </Title>
      {children}
    </Paper>
  );
}

function CharacterCell({ report, name }: { report: ReportModel; name: string }) {
  const detail = describeCharacter(report.characters.get(name));
  return (
    <Text size="sm" span>
      {name}{' '}
      {detail && (
        <Text size="xs" c="dimmed" span>
          {detail}
        </Text>
      )}
    </Text>
  );
}

function DataTable({ head, children, empty }: { head: string[]; children: ReactNode[]; empty: string }) {
  if (children.length === 0) {
    return (
      <Text size="sm" c="dimmed">
        {empty}
      </Text>
    );
  }
  return (
    <ScrollArea type="auto">
      <Table striped highlightOnHover verticalSpacing={6} style={{ whiteSpace: 'nowrap' }}>
        <Table.Thead>
          <Table.Tr>
            {head.map((h) => (
              <Table.Th key={h}>{h}</Table.Th>
            ))}
          </Table.Tr>
        </Table.Thead>
        <Table.Tbody>{children}</Table.Tbody>
      </Table>
    </ScrollArea>
  );
}

function Online({ report, nowMs }: { report: ReportModel; nowMs: number }) {
  const tz = report.tzOffsetMinutes;
  return (
    <Section title="现在在线">
      <DataTable head={['角色', '账号', '地图', '上线', '已在线']} empty="没有人在线。">
        {report.online.map((s) => (
          <Table.Tr key={`${s.character}-${s.startMs}`}>
            <Table.Td>
              <CharacterCell report={report} name={s.character} />
            </Table.Td>
            <Table.Td>{s.account || '?'}</Table.Td>
            <Table.Td>{s.maps[s.maps.length - 1]}</Table.Td>
            <Table.Td>{formatTime(s.startMs, tz)}</Table.Td>
            <Table.Td>{formatDuration(Math.max(0, nowMs - s.startMs))}</Table.Td>
          </Table.Tr>
        ))}
      </DataTable>
    </Section>
  );
}

function DailyCharts({ report }: { report: ReportModel }) {
  const tz = report.tzOffsetMinutes;
  const data = report.days.map((d) => ({
    day: formatDay(d.startMs, tz),
    活跃账号: d.activeAccounts,
    最多同时: d.peak,
    小时: Math.round((d.playMs / HOUR_MS) * 10) / 10,
  }));
  return (
    <SimpleGrid cols={{ base: 1, md: 2 }}>
      <Section title="每日活跃账号">
        <BarChart
          h={220}
          data={data}
          dataKey="day"
          series={[
            { name: '活跃账号', color: 'blue.6' },
            { name: '最多同时', color: 'teal.5' },
          ]}
          withLegend
          tickLine="y"
        />
      </Section>
      <Section title="每日游戏时长（小时）">
        <BarChart h={220} data={data} dataKey="day" series={[{ name: '小时', color: 'indigo.5' }]} tickLine="y" />
      </Section>
    </SimpleGrid>
  );
}

function Concurrency({ report }: { report: ReportModel }) {
  const tz = report.tzOffsetMinutes;
  const data = bucketConcurrency(report.concurrency, report.concurrencyStartMs, report.concurrencyEndMs, BUCKET_MS).map(
    (p) => ({ time: formatTime(p.atMs, tz), 在线: p.count }),
  );
  const peakAt = report.peak48hAtMs === null ? '' : `（${formatTime(report.peak48hAtMs, tz)}）`;
  return (
    <Section title={`同时在线（最近 48 小时）· 最多 ${report.peak48h} 人${peakAt}`}>
      <AreaChart
        h={200}
        data={data}
        dataKey="time"
        series={[{ name: '在线', color: 'blue.6' }]}
        curveType="stepAfter"
        withDots={false}
        tickLine="y"
        xAxisProps={{ minTickGap: 40 }}
        yAxisProps={{ allowDecimals: false }}
      />
    </Section>
  );
}

function useFilter() {
  const [query, setQuery] = useState('');
  const input = (
    <TextInput
      placeholder="搜索账号或角色"
      leftSection={<IconSearch size={16} />}
      value={query}
      onChange={(e) => setQuery(e.currentTarget.value)}
      maw={320}
      mb="sm"
    />
  );
  const needle = query.trim().toLowerCase();
  const matches = (...values: string[]) => !needle || values.some((v) => v.toLowerCase().includes(needle));
  return { input, matches };
}

function Accounts({ report }: { report: ReportModel }) {
  const tz = report.tzOffsetMinutes;
  const { input, matches } = useFilter();
  const rows = report.accounts.filter((a) => matches(a.account, ...a.characters));
  return (
    <Section title="账号（最近 7 天）">
      {input}
      <DataTable head={['账号', '角色', '24 小时', '7 天', '次数', '最后在线', '首次记录']} empty="没有符合的账号。">
        {rows.map((a) => (
          <Table.Tr key={a.account}>
            <Table.Td>
              {a.account}{' '}
              {a.online && (
                <Badge color="green" size="sm" variant="light">
                  在线
                </Badge>
              )}
            </Table.Td>
            <Table.Td>
              <Stack gap={2}>
                {a.characters.map((name) => (
                  <CharacterCell key={name} report={report} name={name} />
                ))}
              </Stack>
            </Table.Td>
            <Table.Td>{formatDuration(a.play24hMs)}</Table.Td>
            <Table.Td>{formatDuration(a.play7dMs)}</Table.Td>
            <Table.Td>{a.sessions7d}</Table.Td>
            <Table.Td>{formatTime(a.lastSeenMs, tz)}</Table.Td>
            <Table.Td>{formatTime(a.firstSeenMs, tz)}</Table.Td>
          </Table.Tr>
        ))}
      </DataTable>
    </Section>
  );
}

function Sessions({ report, nowMs }: { report: ReportModel; nowMs: number }) {
  const tz = report.tzOffsetMinutes;
  const { input, matches } = useFilter();
  const rows = report.sessions.filter((s: SessionModel) => matches(s.account, s.character));
  return (
    <Section title="最近 48 小时的会话">
      {input}
      <DataTable head={['角色', '账号', '开始', '结束', '时长', '地图', '结束方式']} empty="没有符合的会话。">
        {rows.map((s) => (
          <Table.Tr key={`${s.character}-${s.startMs}`}>
            <Table.Td>
              <CharacterCell report={report} name={s.character} />
            </Table.Td>
            <Table.Td>{s.account || '?'}</Table.Td>
            <Table.Td>{formatTime(s.startMs, tz)}</Table.Td>
            <Table.Td>
              {s.endMs === null ? (
                <Badge color="green" size="sm" variant="light">
                  在线
                </Badge>
              ) : (
                formatTime(s.endMs, tz)
              )}
            </Table.Td>
            <Table.Td>{formatDuration((s.endMs ?? nowMs) - s.startMs)}</Table.Td>
            <Table.Td>{s.maps.join(' → ')}</Table.Td>
            <Table.Td c="dimmed">{SESSION_ENDS[s.end]}</Table.Td>
          </Table.Tr>
        ))}
      </DataTable>
    </Section>
  );
}

function Refusals({ report }: { report: ReportModel }) {
  const tz = report.tzOffsetMinutes;
  const head = ['原因', ...report.refusalDays.map((d) => formatDay(d, tz))];
  return (
    <Section title="被拒绝的登录（最近 7 天）">
      <Text size="xs" c="dimmed" mb="sm">
        手机客户端每次启动会用空 token 做一次版本探测，所以“resume refused: unknown or expired token”也会随启动次数增加。
      </Text>
      <DataTable head={head} empty="没有。">
        {report.refusals.map((r) => (
          <Table.Tr key={r.reason}>
            <Table.Td>{r.reason}</Table.Td>
            {r.counts.map((n, i) => (
              <Table.Td key={i}>{n || ''}</Table.Td>
            ))}
          </Table.Tr>
        ))}
      </DataTable>
    </Section>
  );
}
