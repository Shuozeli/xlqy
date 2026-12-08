// The FlatBuffers report (schema/ops/player_dashboard.fbs) as plain values.
// A buffer without the report's file identifier is refused, never guessed at.
import * as flatbuffers from 'flatbuffers';
import { Report } from './generated/xlqy/ops/dashboard/report.js';
import { SessionEnd } from './generated/xlqy/ops/dashboard/session-end.js';
import type { Session } from './generated/xlqy/ops/dashboard/session.js';

export { SessionEnd };

export interface CharacterModel {
  name: string;
  account: string;
  level: number | null;
  profession: string;
  ascClass: string;
  deleted: boolean;
  onlineSecs: number | null;
}

export interface SessionModel {
  character: string;
  account: string;
  startMs: number;
  endMs: number | null;
  end: SessionEnd;
  maps: string[];
}

export interface DayModel {
  startMs: number;
  activeAccounts: number;
  activeCharacters: number;
  playMs: number;
  peak: number;
  newCharacters: string[];
}

export interface AccountModel {
  account: string;
  characters: string[];
  play24hMs: number;
  play7dMs: number;
  sessions7d: number;
  lastSeenMs: number;
  firstSeenMs: number;
  online: boolean;
}

export interface RefusalModel {
  reason: string;
  counts: number[];
}

export interface StatusModel {
  ingestOkMs: number | null;
  snapshotMs: number | null;
  lastAttemptMs: number | null;
  lastError: string;
  collecting: boolean;
  intervalSecs: number;
}

export interface ReportModel {
  generatedMs: number;
  tzOffsetMinutes: number;
  historyStartMs: number | null;
  lastEventMs: number | null;
  status: StatusModel;
  accountsTotal: number | null;
  charactersTotal: number;
  characters: Map<string, CharacterModel>;
  online: SessionModel[];
  activeToday: number;
  activeYesterday: number;
  active7d: number;
  newCharacters7d: number;
  days: DayModel[];
  concurrencyStartMs: number;
  concurrencyEndMs: number;
  concurrency: { atMs: number; count: number }[];
  peak48h: number;
  peak48hAtMs: number | null;
  accounts: AccountModel[];
  sessions: SessionModel[];
  refusalDays: number[];
  refusals: RefusalModel[];
}

const ms = (value: bigint): number => Number(value);
const optionalMs = (value: bigint): number | null => (value < 0n ? null : Number(value));
const text = (value: string | null): string => value ?? '';

function list<T>(length: number, item: (index: number) => T): T[] {
  return Array.from({ length }, (_, index) => item(index));
}

function session(s: Session | null): SessionModel {
  if (!s) throw new Error('report: missing session');
  return {
    character: text(s.character()),
    account: text(s.account()),
    startMs: ms(s.startMs()),
    endMs: optionalMs(s.endMs()),
    end: s.end(),
    maps: list(s.mapsLength(), (i) => s.maps(i)),
  };
}

export function decodeReport(bytes: Uint8Array): ReportModel {
  const bb = new flatbuffers.ByteBuffer(bytes);
  if (bytes.length < 8 || !Report.bufferHasIdentifier(bb)) {
    throw new Error('report: not a player dashboard report');
  }
  const r = Report.getRootAsReport(bb);
  const status = r.status();
  const characters = new Map<string, CharacterModel>();
  for (let i = 0; i < r.charactersLength(); i++) {
    const c = r.characters(i)!;
    const model: CharacterModel = {
      name: text(c.name()),
      account: text(c.account()),
      level: c.level() < 0 ? null : c.level(),
      profession: text(c.profession()),
      ascClass: text(c.ascClass()),
      deleted: c.deleted(),
      onlineSecs: optionalMs(c.onlineSecs()),
    };
    // A live character wins over a deleted one with the same name.
    const old = characters.get(model.name);
    if (!old || old.deleted) characters.set(model.name, model);
  }
  return {
    generatedMs: ms(r.generatedMs()),
    tzOffsetMinutes: r.tzOffsetMinutes(),
    historyStartMs: optionalMs(r.historyStartMs()),
    lastEventMs: optionalMs(r.lastEventMs()),
    status: {
      ingestOkMs: status ? optionalMs(status.ingestOkMs()) : null,
      snapshotMs: status ? optionalMs(status.snapshotMs()) : null,
      lastAttemptMs: status ? optionalMs(status.lastAttemptMs()) : null,
      lastError: text(status?.lastError() ?? null),
      collecting: status?.collecting() ?? false,
      intervalSecs: status?.intervalSecs() ?? 0,
    },
    accountsTotal: r.accountsTotal() < 0 ? null : r.accountsTotal(),
    charactersTotal: r.charactersTotal(),
    characters,
    online: list(r.onlineLength(), (i) => session(r.online(i))),
    activeToday: r.activeToday(),
    activeYesterday: r.activeYesterday(),
    active7d: r.active7d(),
    newCharacters7d: r.newCharacters7d(),
    days: list(r.daysLength(), (i) => {
      const d = r.days(i)!;
      return {
        startMs: ms(d.startMs()),
        activeAccounts: d.activeAccounts(),
        activeCharacters: d.activeCharacters(),
        playMs: ms(d.playMs()),
        peak: d.peak(),
        newCharacters: list(d.newCharactersLength(), (j) => d.newCharacters(j)),
      };
    }),
    concurrencyStartMs: ms(r.concurrencyStartMs()),
    concurrencyEndMs: ms(r.concurrencyEndMs()),
    concurrency: list(r.concurrencyLength(), (i) => {
      const p = r.concurrency(i)!;
      return { atMs: ms(p.atMs()), count: p.count() };
    }),
    peak48h: r.peak48h(),
    peak48hAtMs: optionalMs(r.peak48hAtMs()),
    accounts: list(r.accountsLength(), (i) => {
      const a = r.accounts(i)!;
      return {
        account: text(a.account()),
        characters: list(a.charactersLength(), (j) => a.characters(j)),
        play24hMs: ms(a.play24hMs()),
        play7dMs: ms(a.play7dMs()),
        sessions7d: a.sessions7d(),
        lastSeenMs: ms(a.lastSeenMs()),
        firstSeenMs: ms(a.firstSeenMs()),
        online: a.online(),
      };
    }),
    sessions: list(r.sessionsLength(), (i) => session(r.sessions(i))),
    refusalDays: list(r.refusalDaysLength(), (i) => ms(r.refusalDays(i) ?? 0n)),
    refusals: list(r.refusalsLength(), (i) => {
      const f = r.refusals(i)!;
      return { reason: text(f.reason()), counts: list(f.countsLength(), (j) => f.counts(j) ?? 0) };
    }),
  };
}

/** Fetches the report; `refresh` asks the server to collect first. */
export async function loadReport(refresh = false, signal?: AbortSignal): Promise<ReportModel> {
  const response = await fetch(refresh ? 'api/refresh' : 'api/report', {
    method: refresh ? 'POST' : 'GET',
    cache: 'no-store',
    signal,
  });
  if (!response.ok) throw new Error(`服务器返回 ${response.status}`);
  return decodeReport(new Uint8Array(await response.arrayBuffer()));
}
