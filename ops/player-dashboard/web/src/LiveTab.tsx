// The 实时 tab: a card per online player (what they are doing, where, life
// and mana, their last 日志 lines), the activity feed of every player, and
// chat.
import { Badge, Chip, Group, Paper, Progress, ScrollArea, SimpleGrid, Stack, Text, TextInput } from '@mantine/core';
import { IconMapPin, IconSearch } from '@tabler/icons-react';
import { useState } from 'react';
import {
  CATEGORIES,
  CHANNELS,
  DOINGS,
  describeCommands,
  formatAgo,
  formatDuration,
  formatNumber,
  formatSigned,
} from './format';
import { CharacterCell, ChatLineView, EntryLine, Section, type OpenPlayer } from './parts';
import type { OnlinePlayerModel, ReportModel } from './report';

export function OnlinePlayers({ report, nowMs, onOpen }: { report: ReportModel; nowMs: number; onOpen: OpenPlayer }) {
  return (
    <Section title={`现在在线（${report.onlinePlayers.length}）`}>
      {report.onlinePlayers.length === 0 ? (
        <Text size="sm" c="dimmed">
          没有人在线。
        </Text>
      ) : (
        <SimpleGrid cols={{ base: 1, md: 2, xl: 3 }}>
          {report.onlinePlayers.map((p) => (
            <OnlineCard key={`${p.session.character}-${p.session.startMs}`} report={report} player={p} nowMs={nowMs} onOpen={onOpen} />
          ))}
        </SimpleGrid>
      )}
    </Section>
  );
}

function Vital({ label, value, max, color }: { label: string; value: number | null; max: number | null; color: string }) {
  if (value === null || max === null || max <= 0) return null;
  return (
    <Group gap={6} wrap="nowrap">
      <Text size="xs" c="dimmed" w={28} style={{ flexShrink: 0 }}>
        {label}
      </Text>
      <Progress value={Math.min(100, (100 * value) / max)} color={color} size="sm" style={{ flex: 1 }} />
      <Text size="xs" ff="monospace" style={{ flexShrink: 0 }}>
        {value}/{max}
      </Text>
    </Group>
  );
}

function Metric({ label, value }: { label: string; value: string }) {
  return (
    <div>
      <Text size="xs" c="dimmed">
        {label}
      </Text>
      <Text size="sm" fw={600} style={{ fontVariantNumeric: 'tabular-nums' }}>
        {value}
      </Text>
    </div>
  );
}

export function OnlineCard({
  report,
  player,
  nowMs,
  onOpen,
}: {
  report: ReportModel;
  player: OnlinePlayerModel;
  nowMs: number;
  onOpen: OpenPlayer;
}) {
  const tz = report.tzOffsetMinutes;
  const s = player.session;
  const info = report.characters.get(s.character);
  const doing = DOINGS[player.doing];
  const live = player.live;
  // The freshest place: the server's presence line, else the save once the
  // character has played, else the login line.
  const savedMs = info?.savedMs ?? null;
  const fromLive = live !== null && (savedMs === null || live.atMs >= savedMs);
  const fromSave = !fromLive && info && savedMs !== null && savedMs >= s.startMs;
  const map = fromLive ? live.map : fromSave ? info.map : s.maps[s.maps.length - 1];
  const [x, y] = fromLive ? [live.x, live.y] : fromSave ? [info.x, info.y] : [null, null];
  const place = x !== null && y !== null ? `${map}（${x}, ${y}）` : map;
  const placeAt = fromLive ? ` · 位置 ${formatAgo(live.atMs, nowMs)}` : savedMs !== null ? ` · 存档 ${formatAgo(savedMs, nowMs)}` : '';
  const since = player.sinceMs === null ? '' : `，${formatDuration(Math.max(0, nowMs - player.sinceMs))}`;
  return (
    <Paper withBorder p="md" radius="md">
      <Group justify="space-between" wrap="nowrap" align="flex-start">
        <div style={{ minWidth: 0 }}>
          <CharacterCell report={report} name={s.character} account={s.account} onOpen={onOpen} />
          <Text size="xs" c="dimmed">
            账号 {s.account || '?'} · 已在线 {formatDuration(Math.max(0, nowMs - s.startMs))}
          </Text>
        </div>
        <Badge color={doing.color} variant="filled" style={{ flexShrink: 0 }}>
          {doing.label}
        </Badge>
      </Group>
      <Text size="sm" mt={6}>
        {player.doingDetail || doing.label}
        <Text span size="xs" c="dimmed">
          {since}
        </Text>
      </Text>
      <Group gap={4} mt={2} wrap="nowrap">
        <IconMapPin size={14} style={{ flexShrink: 0 }} />
        <Text size="xs" c="dimmed" style={{ overflowWrap: 'anywhere' }}>
          {place}
          {placeAt}
        </Text>
      </Group>
      {live && (
        <Stack gap={4} mt={6}>
          <Vital label="生命" value={live.life} max={live.lifeMax} color="red" />
          <Vital label="法力" value={live.mana} max={live.manaMax} color="blue" />
          {live.commands && (
            <Text size="xs" c="dimmed">
              最近一分钟：{describeCommands(live.commands)}
            </Text>
          )}
        </Stack>
      )}
      <Group gap="lg" mt="xs">
        <Metric label="10 分钟击杀" value={String(player.kills10m)} />
        <Metric label="1 小时经验" value={formatSigned(player.exp1h)} />
        <Metric label="1 小时金钱" value={formatSigned(player.gold1h)} />
        <Metric label="金钱" value={formatNumber(info?.gold ?? null)} />
      </Group>
      <Stack gap={4} mt="sm">
        {player.recent.length === 0 ? (
          <Text size="xs" c="dimmed">
            这次上线还没有日志。
          </Text>
        ) : (
          player.recent.map((e) => <EntryLine key={`${e.seq}-${e.atMs}`} entry={e} tz={tz} />)
        )}
      </Stack>
    </Paper>
  );
}

export function Feed({ report, onOpen }: { report: ReportModel; onOpen: OpenPlayer }) {
  const [only, setOnly] = useState('all');
  const [query, setQuery] = useState('');
  const needle = query.trim().toLowerCase();
  const present = new Set(report.feed.map((e) => e.category));
  const rows = report.feed.filter(
    (e) =>
      (only === 'all' || e.category === only) &&
      (!needle || [e.character, e.account, e.text, e.place].some((v) => v.toLowerCase().includes(needle))),
  );
  return (
    <Section
      title="实时动态"
      right={
        <TextInput
          size="xs"
          placeholder="搜索角色、物品、怪物"
          leftSection={<IconSearch size={14} />}
          value={query}
          onChange={(e) => setQuery(e.currentTarget.value)}
          w={200}
        />
      }
    >
      <Chip.Group multiple={false} value={only} onChange={(v) => setOnly(v)}>
        <Group gap={6} mb="sm">
          <Chip value="all" size="xs">
            全部
          </Chip>
          {Object.entries(CATEGORIES)
            .filter(([name]) => present.has(name))
            .map(([name, c]) => (
              <Chip key={name} value={name} size="xs" color={c.color}>
                {c.label}
              </Chip>
            ))}
        </Group>
      </Chip.Group>
      {rows.length === 0 ? (
        <Text size="sm" c="dimmed">
          还没有动态。
        </Text>
      ) : (
        <ScrollArea.Autosize mah={560} type="auto">
          <Stack gap={6}>
            {rows.map((e) => (
              <EntryLine
                key={`${e.account}-${e.character}-${e.seq}-${e.atMs}`}
                entry={e}
                tz={report.tzOffsetMinutes}
                withDay
                report={report}
                onOpen={onOpen}
              />
            ))}
          </Stack>
        </ScrollArea.Autosize>
      )}
    </Section>
  );
}

export function ChatPanel({ report, onOpen }: { report: ReportModel; onOpen: OpenPlayer }) {
  const [only, setOnly] = useState('all');
  const [query, setQuery] = useState('');
  const needle = query.trim().toLowerCase();
  const rows = report.chat.filter(
    (c) =>
      (only === 'all' || String(c.channel) === only) &&
      (!needle || [c.character, c.to, c.text].some((v) => v.toLowerCase().includes(needle))),
  );
  return (
    <Section
      title="聊天"
      right={
        <TextInput
          size="xs"
          placeholder="搜索角色或内容"
          leftSection={<IconSearch size={14} />}
          value={query}
          onChange={(e) => setQuery(e.currentTarget.value)}
          w={200}
        />
      }
    >
      <Text size="xs" c="dimmed" mb="xs">
        聊天只实时显示，不保存：只在内存里留最近 500 条，服务重启就没了。
      </Text>
      <Chip.Group multiple={false} value={only} onChange={(v) => setOnly(v)}>
        <Group gap={6} mb="sm">
          <Chip value="all" size="xs">
            全部
          </Chip>
          {Object.entries(CHANNELS).map(([id, c]) => (
            <Chip key={id} value={id} size="xs" color={c.color}>
              {c.label}
            </Chip>
          ))}
        </Group>
      </Chip.Group>
      {rows.length === 0 ? (
        <Text size="sm" c="dimmed">
          还没有聊天。
        </Text>
      ) : (
        <ScrollArea.Autosize mah={420} type="auto">
          <Stack gap={6}>
            {rows.map((c) => (
              <ChatLineView
                key={`${c.atMs}-${c.character}-${c.channel}-${c.to}-${c.text}`}
                line={c}
                tz={report.tzOffsetMinutes}
                withDay
                report={report}
                onOpen={onOpen}
              />
            ))}
          </Stack>
        </ScrollArea.Autosize>
      )}
    </Section>
  );
}
