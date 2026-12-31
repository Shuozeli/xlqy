import { AreaChart, BarChart } from '@mantine/charts';
import {
  Alert,
  Badge,
  Button,
  Group,
  SimpleGrid,
  Stack,
  Table,
  Tabs,
  Text,
  TextInput,
  Title,
} from '@mantine/core';
import { IconAlertTriangle, IconRefresh, IconSearch } from '@tabler/icons-react';
import { useState } from 'react';
import type { LiveState } from './live';
import { FeedbackLabel, FeedbackTab } from './FeedbackTab';
import { Feed, OnlinePlayers } from './LiveTab';
import {
  SESSION_ENDS,
  bucketConcurrency,
  formatAgo,
  formatDay,
  formatDuration,
  formatTime,
  formatZone,
} from './format';
import { CharacterCell, DataTable, Section, Stat, type OpenPlayer } from './parts';
import { PlayerDrawer, type PlayerTarget } from './PlayerDrawer';
import type { ReportModel, SessionModel } from './report';

const HOUR_MS = 3_600_000;
const BUCKET_MS = 10 * 60_000;

export interface DashboardProps {
  report: ReportModel;
  /** The browser clock (ms), for "online for" and staleness. */
  nowMs: number;
  live: LiveState;
  refreshing: boolean;
  loadError: string | null;
  onRefresh: () => void;
}

const LIVE_BADGES: Record<LiveState, { label: string; color: string }> = {
  live: { label: '实时', color: 'green' },
  connecting: { label: '连接中', color: 'gray' },
  retrying: { label: '重连中', color: 'orange' },
};

export function Dashboard({ report, nowMs, live, refreshing, loadError, onRefresh }: DashboardProps) {
  const [target, setTarget] = useState<PlayerTarget | null>(null);
  const open: OpenPlayer = (account, name) => setTarget({ account, name });
  const tz = report.tzOffsetMinutes;
  const t = (ms: number | null, withYear = false) => formatTime(ms, tz, withYear);
  const status = report.status;
  const staleAfterMs = Math.max(6 * status.pollSecs * 1000, 2 * 60_000);
  const stale = status.pollOkMs === null || nowMs - status.pollOkMs > staleAfterMs;
  const badge = LIVE_BADGES[live];

  return (
    <Stack gap="md">
      <Group justify="space-between" align="flex-start" wrap="wrap">
        <div>
          <Group gap="xs">
            <Title order={2}>仙侣奇缘2 · 玩家监控</Title>
            <Badge color={badge.color} variant="dot" size="lg">
              {badge.label}
            </Badge>
          </Group>
          <Text size="sm" c="dimmed">
            存档读取 {formatAgo(status.pollOkMs, nowMs)}（每 {status.pollSecs} 秒）· 服务器日志
            {status.following ? '实时跟随中' : '未连接'} · 最新上下线 {t(report.lastEventMs)} · 时间为 {formatZone(tz)}
          </Text>
        </div>
        <Button leftSection={<IconRefresh size={16} />} variant="light" loading={refreshing} onClick={onRefresh}>
          立即刷新
        </Button>
      </Group>

      {loadError && (
        <Alert color="red" icon={<IconAlertTriangle size={18} />} title="读取失败">
          {loadError}（显示的是上一次的数据）
        </Alert>
      )}
      {status.lastError && (
        <Alert color="orange" icon={<IconAlertTriangle size={18} />} title="采集出错">
          {status.lastError}
        </Alert>
      )}
      {stale && !status.lastError && (
        <Alert color="yellow" icon={<IconAlertTriangle size={18} />}>
          存档很久没有读到了，在线玩家在做什么可能不准。
        </Alert>
      )}

      <SimpleGrid cols={{ base: 2, sm: 3, lg: 5 }}>
        <Stat label="现在在线" value={report.online.length} />
        <Stat label="今天活跃账号" value={report.activeToday} note={`昨天 ${report.activeYesterday}`} />
        <Stat label="7 天活跃账号" value={report.active7d} />
        <Stat label="7 天新角色" value={report.newCharacters7d} note="有记录以来第一次进入游戏" />
        <Stat label="账号 / 角色" value={`${report.accountsTotal ?? '—'} / ${report.charactersTotal}`} note="存档里的总数" />
      </SimpleGrid>

      <Tabs defaultValue="live" keepMounted={false}>
        <Tabs.List>
          <Tabs.Tab value="live">实时</Tabs.Tab>
          <Tabs.Tab value="figures">统计</Tabs.Tab>
          <Tabs.Tab value="accounts">玩家（{report.accounts.length}）</Tabs.Tab>
          <Tabs.Tab value="sessions">上线记录（{report.sessions.length}）</Tabs.Tab>
          <Tabs.Tab value="refusals">被拒绝的登录</Tabs.Tab>
          <Tabs.Tab value="feedback">
            <FeedbackLabel report={report} />
          </Tabs.Tab>
        </Tabs.List>
        <Tabs.Panel value="live" pt="md">
          <Stack gap="md">
            <OnlinePlayers report={report} nowMs={nowMs} onOpen={open} />
            <Feed report={report} onOpen={open} />
          </Stack>
        </Tabs.Panel>
        <Tabs.Panel value="figures" pt="md">
          <Stack gap="md">
            <DailyCharts report={report} />
            <Concurrency report={report} />
          </Stack>
        </Tabs.Panel>
        <Tabs.Panel value="accounts" pt="md">
          <Accounts report={report} onOpen={open} />
        </Tabs.Panel>
        <Tabs.Panel value="sessions" pt="md">
          <Sessions report={report} nowMs={nowMs} onOpen={open} />
        </Tabs.Panel>
        <Tabs.Panel value="refusals" pt="md">
          <Refusals report={report} />
        </Tabs.Panel>
        <Tabs.Panel value="feedback" pt="md">
          <FeedbackTab report={report} nowMs={nowMs} onOpen={open} />
        </Tabs.Panel>
      </Tabs>

      <Text size="xs" c="dimmed">
        上下线记录从 {t(report.historyStartMs, true)} 开始。账号 = 一个玩家。“在做什么”和“实时动态”来自游戏服务器上每个角色的游戏日志
        （击杀、拾取、获得物品、买卖、交易、强化、任务、升级、死亡、金钱、挂机），存档和日志每 {status.pollSecs} 秒读一次；
        这里保存看到过的每一条，不会像游戏里那样只留最近 1000 条。数据只读地取自游戏服务器，不含密码。
      </Text>

      <PlayerDrawer report={report} target={target} nowMs={nowMs} onClose={() => setTarget(null)} />
    </Stack>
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

function Accounts({ report, onOpen }: { report: ReportModel; onOpen: OpenPlayer }) {
  const tz = report.tzOffsetMinutes;
  const { input, matches } = useFilter();
  const rows = report.accounts.filter((a) => matches(a.account, ...a.characters));
  return (
    <Section title="玩家（最近 7 天上线过的账号）">
      <Text size="xs" c="dimmed" mb="sm">
        点角色名看这个角色的全部日志、统计和上线记录。
      </Text>
      {input}
      <DataTable head={['账号', '角色', '24 小时', '7 天', '上线次数', '最后在线', '首次记录']} empty="没有符合的账号。">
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
                  <CharacterCell key={name} report={report} name={name} account={a.account} onOpen={onOpen} />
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

function Sessions({ report, nowMs, onOpen }: { report: ReportModel; nowMs: number; onOpen: OpenPlayer }) {
  const tz = report.tzOffsetMinutes;
  const { input, matches } = useFilter();
  const rows = report.sessions.filter((s: SessionModel) => matches(s.account, s.character));
  return (
    <Section title="最近 48 小时的上线记录">
      <Text size="xs" c="dimmed" mb="sm">
        一条记录 = 一个角色从进入游戏到离开的一段时间。离开的方式有：下线保存、连接断开、同一账号在别处登录（被顶替）、
        服务器重启、离线保留到期，或同一账号换了另一个角色进游戏。
      </Text>
      {input}
      <DataTable head={['角色', '账号', '开始', '结束', '时长', '去过的地图', '结束方式']} empty="没有符合的记录。">
        {rows.map((s) => (
          <Table.Tr key={`${s.character}-${s.startMs}`}>
            <Table.Td>
              <CharacterCell report={report} name={s.character} account={s.account} onOpen={onOpen} />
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
