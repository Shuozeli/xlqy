// The players' 问题反馈: the FlatBuffers list (XPDF), the change the page
// sends (XPDT), and one report as text for a developer.
import * as flatbuffers from 'flatbuffers';
import { formatTime, formatZone } from './format';
import { FeedbackList } from './generated/xlqy/ops/dashboard/feedback-list.js';
import { FeedbackState } from './generated/xlqy/ops/dashboard/feedback-state.js';
import { SetFeedback } from './generated/xlqy/ops/dashboard/set-feedback.js';
import { fetchBytes } from './report';

export { FeedbackState };

const LIST_IDENTIFIER = 'XPDF';
const SET_IDENTIFIER = 'XPDT';
/** The server refuses longer notes (`MAX_NOTE_CHARS`). */
export const MAX_NOTE_CHARS = 500;

export interface FeedbackModel {
  source: string;
  id: number;
  atMs: number;
  account: string;
  character: string;
  level: number;
  map: string;
  x: number;
  y: number;
  text: string;
  details: string;
  state: FeedbackState;
  note: string;
}

export interface FeedbackListModel {
  version: number;
  /** How many the game host keeps; the list holds the newest. */
  total: number;
  /** Newest first. */
  items: FeedbackModel[];
}

export const FEEDBACK_STATES: { state: FeedbackState; label: string; color: string }[] = [
  { state: FeedbackState.New, label: '新', color: 'red' },
  { state: FeedbackState.Investigating, label: '在查', color: 'blue' },
  { state: FeedbackState.Fixed, label: '已修', color: 'green' },
  { state: FeedbackState.NotABug, label: '不是 bug', color: 'gray' },
  { state: FeedbackState.Duplicate, label: '重复', color: 'grape' },
];

export function decodeFeedback(bytes: Uint8Array): FeedbackListModel {
  const bb = new flatbuffers.ByteBuffer(bytes);
  if (bytes.length < 8 || !bb.__has_identifier(LIST_IDENTIFIER)) {
    throw new Error('feedback: not a feedback list');
  }
  const list = FeedbackList.getRootAsFeedbackList(bb);
  return {
    version: Number(list.version()),
    total: list.total(),
    items: Array.from({ length: list.itemsLength() }, (_, i) => {
      const f = list.items(i)!;
      return {
        source: f.source() ?? '',
        id: Number(f.id()),
        atMs: Number(f.atMs()),
        account: f.account() ?? '',
        character: f.character() ?? '',
        level: f.level(),
        map: f.map() ?? '',
        x: f.x(),
        y: f.y(),
        text: f.text() ?? '',
        details: f.details() ?? '',
        state: f.state(),
        note: f.note() ?? '',
      };
    }),
  };
}

export type FeedbackChange = Pick<FeedbackModel, 'source' | 'id' | 'state' | 'note'>;

export function encodeChange({ source, id, state, note }: FeedbackChange): Uint8Array<ArrayBuffer> {
  const builder = new flatbuffers.Builder(256);
  const change = SetFeedback.createSetFeedback(
    builder,
    builder.createString(source),
    BigInt(id),
    state,
    builder.createString(note),
  );
  builder.finish(change, SET_IDENTIFIER);
  return new Uint8Array(builder.asUint8Array());
}

export async function loadFeedback(signal?: AbortSignal): Promise<FeedbackListModel> {
  return decodeFeedback(await fetchBytes('api/feedback', { signal }));
}

/** Stores a state and a note; answers the list as it is then. */
export async function saveFeedback(change: FeedbackChange): Promise<FeedbackListModel> {
  return decodeFeedback(await fetchBytes('api/feedback', { method: 'POST', body: encodeChange(change) }));
}

/** One report for a developer. The account stays out of it. */
export function describeFeedback(f: FeedbackModel, tzOffsetMinutes: number): string {
  return [
    `反馈 #${f.id}`,
    `时间：${formatTime(f.atMs, tzOffsetMinutes, true)}（${formatZone(tzOffsetMinutes)}）`,
    `角色：${f.character}，${f.level} 级`,
    `位置：${f.map}（${f.x}, ${f.y}）`,
    `客户端：${f.details}`,
    '',
    f.text,
  ].join('\n');
}

/**
 * Puts `text` on the clipboard. The page is usually served over plain HTTP on
 * a private address, where browsers have no `navigator.clipboard`.
 */
export async function copyText(text: string): Promise<boolean> {
  if (navigator.clipboard) {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      // Not allowed: try the old way.
    }
  }
  const area = document.createElement('textarea');
  area.value = text;
  area.style.position = 'fixed';
  area.style.opacity = '0';
  document.body.append(area);
  area.select();
  try {
    return document.execCommand('copy');
  } catch {
    return false;
  } finally {
    area.remove();
  }
}
