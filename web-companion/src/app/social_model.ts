// Plain copies of the facade's 队伍 / 帮派 / 交易 / 附近玩家 projection and the
// 挂机设置 form. Every wasm-heap object is freed after copying.
import type {
  AssistantConfigView,
  GuildView,
  PersonRowView,
  SocialView,
  TeamView,
  TradeSideView,
  TradeView,
} from '../generated/facade/xlqy_web_facade.js';
import { take } from './take';
import { type ItemRow, item } from './item_row';
import { type AssistantPages, toPages } from './assistant_pages';

export interface Person {
  readonly name: string;
  readonly level: number;
  readonly presence: string;
  readonly note: string;
}

export interface Team {
  readonly inTeam: boolean;
  readonly isLeader: boolean;
  readonly members: readonly Person[];
  /** Who invites / wants to join, oldest first. */
  readonly invitations: readonly string[];
  readonly applications: readonly string[];
}

export interface Guild {
  readonly joined: boolean;
  readonly name: string;
  readonly info: ReadonlyArray<{ readonly label: string; readonly value: string }>;
  readonly members: readonly Person[];
  readonly notices: readonly string[];
  readonly invitations: readonly string[];
  readonly applications: readonly string[];
  readonly result: string;
}

export interface TradeSide {
  readonly gold: string;
  readonly locked: boolean;
  readonly confirmed: boolean;
  readonly items: readonly ItemRow[];
}

export interface Trade {
  readonly active: boolean;
  readonly partner: string;
  readonly mine: TradeSide;
  readonly theirs: TradeSide;
  readonly reason: string;
  readonly invitations: readonly string[];
}

export interface Social {
  readonly friendRequests: readonly string[];
  readonly team: Team;
  readonly guild: Guild;
  readonly trade: Trade;
  readonly nearbyPlayers: readonly Person[];
}

export interface Toggle {
  readonly key: string;
  readonly label: string;
  readonly on: boolean;
  readonly note: string;
}

export interface MedicineRow {
  readonly label: string;
  readonly enabled: boolean;
  readonly threshold: number;
  readonly interval: number;
  readonly item: string;
}

export interface SkillSlot {
  readonly quick: number;
  readonly intervalSeconds: number;
  readonly disabled: boolean;
}

export interface AssistantConfig {
  readonly synchronized: boolean;
  readonly editable: boolean;
  readonly dirty: boolean;
  readonly saving: boolean;
  readonly canSave: boolean;
  readonly feedback: string;
  readonly problem: string;
  readonly activities: readonly Toggle[];
  readonly basics: readonly Toggle[];
  readonly medicineEnabled: boolean;
  readonly medicine: readonly MedicineRow[];
  readonly meditationEnabled: boolean;
  readonly escapeEnabled: boolean;
  readonly attackSlots: readonly SkillSlot[];
  readonly supportSlots: readonly SkillSlot[];
  /** 目标过滤, 打坐/逃跑 rows, 效率保护, 自动聊天. */
  readonly pages: AssistantPages;
}

function person(row: PersonRowView): Person {
  return take(row, (r) => ({ name: r.name, level: r.level, presence: r.presence, note: r.note }));
}

function team(value: TeamView): Team {
  return take(value, (t) => ({
    inTeam: t.in_team,
    isLeader: t.is_leader,
    members: t.members.map(person),
    invitations: t.invitations,
    applications: t.applications,
  }));
}

function guild(value: GuildView): Guild {
  return take(value, (g) => ({
    joined: g.joined,
    name: g.name,
    info: g.info.map((row) => take(row, (r) => ({ label: r.label, value: r.value }))),
    members: g.members.map(person),
    notices: g.notices,
    invitations: g.invitations,
    applications: g.applications,
    result: g.result,
  }));
}

function side(value: TradeSideView): TradeSide {
  return take(value, (s) => ({ gold: s.gold, locked: s.locked, confirmed: s.confirmed, items: s.items.map(item) }));
}

function trade(value: TradeView): Trade {
  return take(value, (t) => ({
    active: t.active,
    partner: t.partner,
    mine: side(t.mine),
    theirs: side(t.theirs),
    reason: t.reason,
    invitations: t.invitations,
  }));
}

export function toSocial(value: SocialView): Social {
  return take(value, (s) => ({
    friendRequests: s.friend_requests,
    team: team(s.team),
    guild: guild(s.guild),
    trade: trade(s.trade),
    nearbyPlayers: s.nearby_players.map(person),
  }));
}

export function toAssistantConfig(value: AssistantConfigView): AssistantConfig {
  return take(value, (c) => ({
    synchronized: c.synchronized,
    editable: c.editable,
    dirty: c.dirty,
    saving: c.saving,
    canSave: c.can_save,
    feedback: c.feedback,
    problem: c.problem,
    activities: c.activities.map(toggle),
    basics: c.basics.map(toggle),
    medicineEnabled: c.medicine_enabled,
    medicine: c.medicine.map((row) =>
      take(row, (r) => ({
        label: r.label,
        enabled: r.enabled,
        threshold: r.threshold,
        interval: r.interval,
        item: r.item,
      })),
    ),
    meditationEnabled: c.meditation_enabled,
    escapeEnabled: c.escape_enabled,
    attackSlots: c.attack_slots.map(slot),
    supportSlots: c.support_slots.map(slot),
    pages: toPages(c.pages),
  }));
}

function toggle(row: { key: string; label: string; on: boolean; note: string; free(): void }): Toggle {
  return take(row, (r) => ({ key: r.key, label: r.label, on: r.on, note: r.note }));
}

function slot(row: { quick: number; interval_seconds: number; disabled: boolean; free(): void }): SkillSlot {
  return take(row, (r) => ({ quick: r.quick, intervalSeconds: r.interval_seconds, disabled: r.disabled }));
}
