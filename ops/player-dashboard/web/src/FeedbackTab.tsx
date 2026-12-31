// The 反馈 tab: what players reported from inside the game, newest first,
// with the operator's state and note. What a player wrote is shown as plain
// text, never as markup.
import { Alert, Anchor, Badge, Button, Chip, Group, Loader, NativeSelect, Paper, Stack, Text, TextInput } from '@mantine/core';
import { IconAlertTriangle, IconMapPin, IconSearch } from '@tabler/icons-react';
import { useEffect, useState } from 'react';
import {
  FEEDBACK_STATES,
  FeedbackState,
  MAX_NOTE_CHARS,
  copyText,
  describeFeedback,
  loadFeedback,
  saveFeedback,
  type FeedbackListModel,
  type FeedbackModel,
} from './feedback';
import { formatAgo, formatTime } from './format';
import { Section, type OpenPlayer } from './parts';
import type { ReportModel } from './report';

/** `反馈`, how many are new, and whether the last read failed. */
export function FeedbackLabel({ report }: { report: ReportModel }) {
  const { newCount, lastError } = report.feedback;
  return (
    <Group gap={6} wrap="nowrap">
      反馈
      {newCount > 0 && (
        <Badge color="red" size="sm" variant="filled">
          {newCount}
        </Badge>
      )}
      {lastError && (
        <Badge color="orange" size="sm" variant="light">
          读取失败
        </Badge>
      )}
    </Group>
  );
}

export function FeedbackTab({ report, nowMs, onOpen }: { report: ReportModel; nowMs: number; onOpen: OpenPlayer }) {
  const [list, setList] = useState<FeedbackListModel | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [only, setOnly] = useState('all');
  const [query, setQuery] = useState('');
  const status = report.feedback;

  // An answer that was overtaken by a newer one is dropped.
  const take = (next: FeedbackListModel) => {
    setList((held) => (held && held.version > next.version ? held : next));
    setError(null);
  };

  // Again whenever the live report says that the list changed, and with every
  // report after a failure.
  useEffect(() => {
    if (!error && list?.version === status.version) return;
    const controller = new AbortController();
    loadFeedback(controller.signal)
      .then(take)
      .catch((e: unknown) => {
        if (!controller.signal.aborted) setError(e instanceof Error ? e.message : String(e));
      });
    return () => controller.abort();
  }, [status.version, error ? report.generatedMs : 0]);

  const needle = query.trim().toLowerCase();
  const items = list?.items ?? [];
  const rows = items.filter(
    (f) =>
      (only === 'all' || f.state === Number(only)) &&
      (!needle || [`#${f.id}`, f.character, f.map, f.text, f.details, f.note].some((v) => v.toLowerCase().includes(needle))),
  );

  return (
    <Section
      title="玩家反馈"
      right={
        <TextInput
          size="xs"
          placeholder="搜索内容、角色、地图、备注"
          leftSection={<IconSearch size={14} />}
          value={query}
          onChange={(e) => setQuery(e.currentTarget.value)}
          w={240}
        />
      }
    >
      <Stack gap="sm">
        {status.lastError && (
          <Alert color="orange" icon={<IconAlertTriangle size={18} />} title="上一次读取反馈失败">
            {status.lastError}
            <br />
            上次读到：{formatAgo(status.readOkMs, nowMs)}
          </Alert>
        )}
        {error && (
          <Alert color="red" icon={<IconAlertTriangle size={18} />}>
            读取失败：{error}
          </Alert>
        )}
        <Chip.Group multiple={false} value={only} onChange={(v) => setOnly(v)}>
          <Group gap={6}>
            <Chip value="all" size="xs">
              全部（{items.length}）
            </Chip>
            {FEEDBACK_STATES.map(({ state, label, color }) => (
              <Chip key={state} value={String(state)} size="xs" color={color}>
                {label}（{items.filter((f) => f.state === state).length}）
              </Chip>
            ))}
          </Group>
        </Chip.Group>
        {list && list.total > items.length && (
          <Text size="xs" c="dimmed">
            只列出最新的 {items.length} 条，游戏服务器上一共有 {list.total} 条。
          </Text>
        )}
        {!list ? (
          !error && <Loader size="sm" />
        ) : items.length === 0 ? (
          <Text size="sm" c="dimmed">
            {status.readOkMs === null
              ? '还没有从游戏服务器读到反馈。'
              : status.noFile
                ? '还没有玩家发来反馈。游戏服务器收到第一条时才会建立反馈文件。'
                : '还没有玩家发来反馈。'}
          </Text>
        ) : rows.length === 0 ? (
          <Text size="sm" c="dimmed">
            没有符合的反馈。
          </Text>
        ) : (
          rows.map((f) => (
            <Entry key={`${f.source}-${f.id}-${f.atMs}`} item={f} tz={report.tzOffsetMinutes} onOpen={onOpen} onSaved={take} />
          ))
        )}
      </Stack>
    </Section>
  );
}

function Entry({
  item,
  tz,
  onOpen,
  onSaved,
}: {
  item: FeedbackModel;
  tz: number;
  onOpen: OpenPlayer;
  onSaved: (list: FeedbackListModel) => void;
}) {
  /** The note while it is being written; null: as stored. */
  const [draft, setDraft] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState('');
  const [copied, setCopied] = useState('');
  const name = `反馈 #${item.id}`;
  const color = FEEDBACK_STATES.find((s) => s.state === item.state)?.color ?? 'gray';

  const save = async (state: FeedbackState, note: string) => {
    setSaving(true);
    try {
      onSaved(await saveFeedback({ source: item.source, id: item.id, state, note }));
      setError('');
      return true;
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      return false;
    } finally {
      setSaving(false);
    }
  };
  const saveNote = async () => {
    if (draft !== null && (await save(item.state, draft))) setDraft(null);
  };
  const copy = async () => {
    setCopied((await copyText(describeFeedback(item, tz))) ? '已复制' : '复制失败');
    window.setTimeout(() => setCopied(''), 2_000);
  };

  return (
    <Paper withBorder p="sm" radius="md" role="article" aria-label={name}>
      <Group justify="space-between" wrap="wrap" gap="xs">
        <Group gap={8} wrap="wrap">
          <Badge color={color} variant="light" size="sm">
            #{item.id}
          </Badge>
          <Text size="xs" c="dimmed" ff="monospace">
            {formatTime(item.atMs, tz, true)}
          </Text>
          <Anchor component="button" type="button" size="sm" onClick={() => onOpen(item.account, item.character)}>
            {item.character}
          </Anchor>
          <Text size="xs" c="dimmed">
            Lv{item.level}
          </Text>
          <Group gap={2} wrap="nowrap">
            <IconMapPin size={14} style={{ flexShrink: 0 }} />
            <Text size="xs" c="dimmed">
              {item.map}（{item.x}, {item.y}）
            </Text>
          </Group>
        </Group>
        <Button size="compact-xs" variant="default" onClick={() => void copy()}>
          {copied || '复制'}
        </Button>
      </Group>
      <Text size="sm" my={6} style={{ whiteSpace: 'pre-wrap', overflowWrap: 'anywhere' }}>
        {item.text}
      </Text>
      <Text size="xs" c="dimmed" style={{ overflowWrap: 'anywhere' }}>
        {item.details}
      </Text>
      <Group gap="xs" mt="xs" wrap="wrap">
        <NativeSelect
          size="xs"
          aria-label={`${name}的状态`}
          value={String(item.state)}
          disabled={saving}
          data={FEEDBACK_STATES.map(({ state, label }) => ({ value: String(state), label }))}
          onChange={(e) => void save(Number(e.currentTarget.value), item.note)}
        />
        <TextInput
          size="xs"
          aria-label={`${name}的备注`}
          placeholder="备注"
          maxLength={MAX_NOTE_CHARS}
          value={draft ?? item.note}
          onChange={(e) => setDraft(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.nativeEvent.isComposing) void saveNote();
          }}
          style={{ flex: 1, minWidth: 200 }}
        />
        {draft !== null && draft !== item.note && (
          <Button size="xs" loading={saving} onClick={() => void saveNote()}>
            保存备注
          </Button>
        )}
      </Group>
      {error && (
        <Text size="xs" c="red" mt={4}>
          没有保存：{error}
        </Text>
      )}
    </Paper>
  );
}
