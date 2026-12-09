// The FlatBuffers bodies (schema/ops/player_dashboard.fbs) as plain values.
// A buffer without the expected file identifier is refused, never guessed at:
// a Report carries XPDR, a PlayerDetail XPDP.
import * as flatbuffers from 'flatbuffers';
import type { CharacterInfo } from './generated/xlqy/ops/dashboard/character-info.js';
import type { ChatLine } from './generated/xlqy/ops/dashboard/chat-line.js';
import type { Live } from './generated/xlqy/ops/dashboard/live.js';
import { Doing } from './generated/xlqy/ops/dashboard/doing.js';
import type { LogEntry } from './generated/xlqy/ops/dashboard/log-entry.js';
import type { OnlinePlayer } from './generated/xlqy/ops/dashboard/online-player.js';
import { PlayerDetail } from './generated/xlqy/ops/dashboard/player-detail.js';
import { Report } from './generated/xlqy/ops/dashboard/report.js';
import { SessionEnd } from './generated/xlqy/ops/dashboard/session-end.js';
import type { Session } from './generated/xlqy/ops/dashboard/session.js';
import type { StatePoint } from './generated/xlqy/ops/dashboard/state-point.js';

export { Doing, SessionEnd };

const DETAIL_IDENTIFIER = 'XPDP';

export interface CharacterModel {
  name: string;
  account: string;
  level: number | null;
  profession: string;
  ascClass: string;
  deleted: boolean;
  onlineSecs: number | null;
  savedMs: number | null;
  map: string;
  x: number | null;
  y: number | null;
  gold: number | null;
  exp: number | null;
  vending: boolean;
  guild: string;
}

export interface SessionModel {
  character: string;
  account: string;
  startMs: number;
  endMs: number | null;
  end: SessionEnd;
  maps: string[];
}

export interface LogEntryModel {
  character: string;
  account: string;
  seq: number;
  atMs: number;
  category: string;
  kind: string;
  text: string;
  subject: string;
  place: string;
  quantity: number;
  goldDelta: number;
}

export interface LiveModel {
  atMs: number;
  map: string;
  x: number | null;
  y: number | null;
  level: number | null;
  life: number | null;
  lifeMax: number | null;
  mana: number | null;
  manaMax: number | null;
  dead: boolean;
  /** Client commands of the last minute: `Attack:4,Move:2`. */
  commands: string;
}

export interface ChatLineModel {
  atMs: number;
  character: string;
  /** 0 world, 1 map, 2 near, 3 team, 4 guild, 5 private. */
  channel: number;
  to: string;
  text: string;
  muted: boolean;
}

export interface OnlinePlayerModel {
  session: SessionModel;
  doing: Doing;
  doingDetail: string;
  sinceMs: number | null;
  kills10m: number;
  kills1h: number;
  exp1h: number;
  gold1h: number;
  lastEntryMs: number | null;
  /** Newest first. */
  recent: LogEntryModel[];
  /** The server's latest presence line (null until the server writes them). */
  live: LiveModel | null;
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
  following: boolean;
  followSinceMs: number | null;
  lastLineMs: number | null;
  pollOkMs: number | null;
  pollSecs: number;
  lastAttemptMs: number | null;
  lastError: string;
}

export interface ReportModel {
  generatedMs: number;
  version: number;
  tzOffsetMinutes: number;
  historyStartMs: number | null;
  lastEventMs: number | null;
  status: StatusModel;
  accountsTotal: number | null;
  charactersTotal: number;
  /** By name; a live character wins over a deleted one with the same name. */
  characters: Map<string, CharacterModel>;
  online: SessionModel[];
  onlinePlayers: OnlinePlayerModel[];
  /** Every character's newest 日志 entries, newest first. */
  feed: LogEntryModel[];
  /** Every channel, newest first. */
  chat: ChatLineModel[];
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

export interface NameCountModel {
  name: string;
  count: number;
  total: number;
}

export interface StatePointModel {
  atMs: number;
  level: number | null;
  exp: number | null;
  gold: number | null;
  map: string;
  x: number | null;
  y: number | null;
}

export interface PlayerDetailModel {
  generatedMs: number;
  character: CharacterModel;
  online: OnlinePlayerModel | null;
  /** Newest first. */
  entries: LogEntryModel[];
  /** 0: no older entry matches. */
  nextBeforeSeq: number;
  /** Newest first. */
  sessions: SessionModel[];
  play7dMs: number;
  windowDays: number;
  kills: NameCountModel[];
  items: NameCountModel[];
  goldIn: number;
  goldOut: number;
  levels: StatePointModel[];
  trail: StatePointModel[];
  /** Said by the character or privately to it, newest first. */
  chat: ChatLineModel[];
}

const ms = (value: bigint): number => Number(value);
const optional = (value: bigint): number | null => (value < 0n ? null : Number(value));
const optional32 = (value: number): number | null => (value < 0 ? null : value);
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
    endMs: optional(s.endMs()),
    end: s.end(),
    maps: list(s.mapsLength(), (i) => s.maps(i)),
  };
}

function character(c: CharacterInfo | null): CharacterModel {
  if (!c) throw new Error('report: missing character');
  return {
    name: text(c.name()),
    account: text(c.account()),
    level: optional32(c.level()),
    profession: text(c.profession()),
    ascClass: text(c.ascClass()),
    deleted: c.deleted(),
    onlineSecs: optional(c.onlineSecs()),
    savedMs: optional(c.savedMs()),
    map: text(c.map()),
    x: optional32(c.x()),
    y: optional32(c.y()),
    gold: optional(c.gold()),
    exp: optional(c.exp()),
    vending: c.vending(),
    guild: text(c.guild()),
  };
}

function logEntry(e: LogEntry | null): LogEntryModel {
  if (!e) throw new Error('report: missing 日志 entry');
  return {
    character: text(e.character()),
    account: text(e.account()),
    seq: ms(e.seq()),
    atMs: ms(e.atMs()),
    category: text(e.category()),
    kind: text(e.kind()),
    text: text(e.text()),
    subject: text(e.subject()),
    place: text(e.place()),
    quantity: ms(e.quantity()),
    goldDelta: ms(e.goldDelta()),
  };
}

function live(l: Live | null): LiveModel | null {
  if (!l) return null;
  return {
    atMs: ms(l.atMs()),
    map: text(l.map()),
    x: optional32(l.x()),
    y: optional32(l.y()),
    level: optional32(l.level()),
    life: optional32(l.life()),
    lifeMax: optional32(l.lifeMax()),
    mana: optional32(l.mana()),
    manaMax: optional32(l.manaMax()),
    dead: l.dead(),
    commands: text(l.commands()),
  };
}

function chatLine(c: ChatLine | null): ChatLineModel {
  if (!c) throw new Error('report: missing chat line');
  return {
    atMs: ms(c.atMs()),
    character: text(c.character()),
    channel: c.channel(),
    to: text(c.to()),
    text: text(c.text()),
    muted: c.muted(),
  };
}

function onlinePlayer(o: OnlinePlayer | null): OnlinePlayerModel {
  if (!o) throw new Error('report: missing online player');
  return {
    session: session(o.session()),
    doing: o.doing(),
    doingDetail: text(o.doingDetail()),
    sinceMs: optional(o.sinceMs()),
    kills10m: o.kills10m(),
    kills1h: o.kills1h(),
    exp1h: ms(o.exp1h()),
    gold1h: ms(o.gold1h()),
    lastEntryMs: optional(o.lastEntryMs()),
    recent: list(o.recentLength(), (i) => logEntry(o.recent(i))),
    live: live(o.live()),
  };
}

function statePoint(p: StatePoint | null): StatePointModel {
  if (!p) throw new Error('report: missing state point');
  return {
    atMs: ms(p.atMs()),
    level: optional32(p.level()),
    exp: optional(p.exp()),
    gold: optional(p.gold()),
    map: text(p.map()),
    x: optional32(p.x()),
    y: optional32(p.y()),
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
    const model = character(r.characters(i));
    const old = characters.get(model.name);
    if (!old || old.deleted) characters.set(model.name, model);
  }
  return {
    generatedMs: ms(r.generatedMs()),
    version: ms(r.version()),
    tzOffsetMinutes: r.tzOffsetMinutes(),
    historyStartMs: optional(r.historyStartMs()),
    lastEventMs: optional(r.lastEventMs()),
    status: {
      following: status?.following() ?? false,
      followSinceMs: status ? optional(status.followSinceMs()) : null,
      lastLineMs: status ? optional(status.lastLineMs()) : null,
      pollOkMs: status ? optional(status.pollOkMs()) : null,
      pollSecs: status?.pollSecs() ?? 0,
      lastAttemptMs: status ? optional(status.lastAttemptMs()) : null,
      lastError: text(status?.lastError() ?? null),
    },
    accountsTotal: r.accountsTotal() < 0 ? null : r.accountsTotal(),
    charactersTotal: r.charactersTotal(),
    characters,
    online: list(r.onlineLength(), (i) => session(r.online(i))),
    onlinePlayers: list(r.onlinePlayersLength(), (i) => onlinePlayer(r.onlinePlayers(i))),
    feed: list(r.feedLength(), (i) => logEntry(r.feed(i))),
    chat: list(r.chatLength(), (i) => chatLine(r.chat(i))),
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
    peak48hAtMs: optional(r.peak48hAtMs()),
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

export function decodeDetail(bytes: Uint8Array): PlayerDetailModel {
  const bb = new flatbuffers.ByteBuffer(bytes);
  if (bytes.length < 8 || !bb.__has_identifier(DETAIL_IDENTIFIER)) {
    throw new Error('detail: not a player detail');
  }
  const d = PlayerDetail.getRootAsPlayerDetail(bb);
  const online = d.online();
  const names = (length: number, get: (i: number) => { name(): string | null; count(): bigint; total(): bigint } | null) =>
    list(length, (i) => {
      const n = get(i)!;
      return { name: text(n.name()), count: ms(n.count()), total: ms(n.total()) };
    });
  return {
    generatedMs: ms(d.generatedMs()),
    character: character(d.character()),
    online: online ? onlinePlayer(online) : null,
    entries: list(d.entriesLength(), (i) => logEntry(d.entries(i))),
    nextBeforeSeq: ms(d.nextBeforeSeq()),
    sessions: list(d.sessionsLength(), (i) => session(d.sessions(i))),
    play7dMs: ms(d.play7dMs()),
    windowDays: d.windowDays(),
    kills: names(d.killsLength(), (i) => d.kills(i)),
    items: names(d.itemsLength(), (i) => d.items(i)),
    goldIn: ms(d.goldIn()),
    goldOut: ms(d.goldOut()),
    levels: list(d.levelsLength(), (i) => statePoint(d.levels(i))),
    trail: list(d.trailLength(), (i) => statePoint(d.trail(i))),
    chat: list(d.chatLength(), (i) => chatLine(d.chat(i))),
  };
}

async function fetchBytes(url: string, init: RequestInit): Promise<Uint8Array> {
  const response = await fetch(url, { cache: 'no-store', ...init });
  if (!response.ok) throw new Error(`服务器返回 ${response.status}`);
  return new Uint8Array(await response.arrayBuffer());
}

/** Fetches the report; `refresh` asks the server to read the save first. */
export async function loadReport(refresh = false, signal?: AbortSignal): Promise<ReportModel> {
  const bytes = await fetchBytes(refresh ? 'api/refresh' : 'api/report', { method: refresh ? 'POST' : 'GET', signal });
  return decodeReport(bytes);
}

export interface DetailQuery {
  account: string;
  name: string;
  /** Entries older than this sequence (0: the newest). */
  before?: number;
  /** Only this 日志 category (Combat, Drop, ...). */
  category?: string;
}

export function detailUrl({ account, name, before = 0, category = '' }: DetailQuery): string {
  const params = new URLSearchParams();
  if (before > 0) params.set('before', String(before));
  if (category) params.set('category', category);
  const query = params.toString();
  return `api/player/${encodeURIComponent(account)}/${encodeURIComponent(name)}${query ? `?${query}` : ''}`;
}

export async function loadDetail(query: DetailQuery, signal?: AbortSignal): Promise<PlayerDetailModel> {
  return decodeDetail(await fetchBytes(detailUrl(query), { signal }));
}
