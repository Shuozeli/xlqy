// Small pieces shared by the dashboard's tabs and the player drawer.
import { Anchor, Badge, Group, Paper, ScrollArea, Table, Text, Title } from '@mantine/core';
import type { ReactNode } from 'react';
import { category, channel, describeCharacter, formatClock, formatTime } from './format';
import type { ChatLineModel, LogEntryModel, ReportModel } from './report';

/** Opens a character's history. */
export type OpenPlayer = (account: string, name: string) => void;

export function Section({ title, right, children }: { title: ReactNode; right?: ReactNode; children: ReactNode }) {
  return (
    <Paper withBorder p="md" radius="md">
      <Group justify="space-between" mb="sm" wrap="wrap" gap="xs">
        <Title order={4}>{title}</Title>
        {right}
      </Group>
      {children}
    </Paper>
  );
}

export function Stat({ label, value, note }: { label: string; value: ReactNode; note?: string }) {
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

/** A character's name (opens its history) and `Lv120 道士 四转`. */
export function CharacterCell({
  report,
  name,
  account,
  onOpen,
}: {
  report: ReportModel;
  name: string;
  account?: string;
  onOpen: OpenPlayer;
}) {
  const info = report.characters.get(name);
  const owner = info?.account ?? account ?? '';
  const detail = describeCharacter(info);
  return (
    <Text size="sm" span>
      {owner ? (
        <Anchor component="button" type="button" size="sm" onClick={() => onOpen(owner, name)}>
          {name}
        </Anchor>
      ) : (
        name
      )}{' '}
      {detail && (
        <Text size="xs" c="dimmed" span>
          {detail}
        </Text>
      )}
    </Text>
  );
}

export function CategoryBadge({ name }: { name: string }) {
  const c = category(name);
  return (
    <Badge color={c.color} variant="light" size="sm" miw={44}>
      {c.label}
    </Badge>
  );
}

/** One 日志 line: time, category, (character,) text, place. */
export function EntryLine({
  entry,
  tz,
  withDay = false,
  report,
  onOpen,
}: {
  entry: LogEntryModel;
  tz: number;
  withDay?: boolean;
  /** Show the character (the feed of every player). */
  report?: ReportModel;
  onOpen?: OpenPlayer;
}) {
  return (
    <Group gap={8} wrap="nowrap" align="baseline">
      <Text size="xs" c="dimmed" ff="monospace" style={{ flexShrink: 0 }}>
        {withDay ? formatTime(entry.atMs, tz) : formatClock(entry.atMs, tz)}
      </Text>
      <CategoryBadge name={entry.category} />
      {report && onOpen && (
        <Anchor
          component="button"
          type="button"
          size="sm"
          style={{ flexShrink: 0 }}
          onClick={() => onOpen(entry.account, entry.character)}
        >
          {entry.character}
        </Anchor>
      )}
      <Text size="sm" style={{ minWidth: 0, overflowWrap: 'anywhere' }}>
        {entry.text}
        {entry.place && entry.kind !== 'Died' && (
          <Text span size="xs" c="dimmed">
            {' '}
            · {entry.place}
          </Text>
        )}
      </Text>
    </Group>
  );
}

export function DataTable({ head, children, empty }: { head: string[]; children: ReactNode[]; empty: string }) {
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

/** One chat line: time, channel, speaker (opens its history), recipient, text. */
export function ChatLineView({
  line,
  tz,
  withDay = false,
  report,
  onOpen,
}: {
  line: ChatLineModel;
  tz: number;
  withDay?: boolean;
  report?: ReportModel;
  onOpen?: OpenPlayer;
}) {
  const c = channel(line.channel);
  const account = report?.characters.get(line.character)?.account;
  return (
    <Group gap={8} wrap="nowrap" align="baseline">
      <Text size="xs" c="dimmed" ff="monospace" style={{ flexShrink: 0 }}>
        {withDay ? formatTime(line.atMs, tz) : formatClock(line.atMs, tz)}
      </Text>
      <Badge color={c.color} variant="light" size="sm" miw={44}>
        {c.label}
      </Badge>
      {account && onOpen ? (
        <Anchor component="button" type="button" size="sm" style={{ flexShrink: 0 }} onClick={() => onOpen(account, line.character)}>
          {line.character}
        </Anchor>
      ) : (
        <Text size="sm" fw={500} style={{ flexShrink: 0 }}>
          {line.character}
        </Text>
      )}
      {line.to && (
        <Text size="xs" c="dimmed" style={{ flexShrink: 0 }}>
          → {line.to}
        </Text>
      )}
      <Text size="sm" style={{ minWidth: 0, overflowWrap: 'anywhere' }}>
        {line.text}
        {line.muted && (
          <Text span size="xs" c="red">
            {' '}
            （禁言中，别人看不到）
          </Text>
        )}
      </Text>
    </Group>
  );
}
