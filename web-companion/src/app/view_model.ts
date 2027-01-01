// Plain, immutable copies of the WASM facade's typed projection. The page
// renders only these; the wasm-heap view objects are freed right away.
import type { AppView, CharacterCreateView, SheetView } from '../generated/facade/xlqy_web_facade.js';
import { type ItemRow, item } from './item_row';
import { type Play, toPlay } from './play_model';
import { take } from './take';

export type { ItemRow } from './item_row';
export { item } from './item_row';

export const Screen = {
  Login: 0,
  Connecting: 1,
  CharacterSelect: 2,
  EnteringGame: 3,
  InWorld: 4,
  CharacterCreate: 5,
} as const;
export type ScreenId = (typeof Screen)[keyof typeof Screen];

export interface CharacterRow {
  readonly name: string;
  readonly level: number;
  readonly archetype: string;
  readonly map: string;
}

export interface StatRow {
  readonly label: string;
  readonly value: string;
}


export interface FriendRow {
  readonly name: string;
  readonly presence: string;
}

export interface Sheet {
  readonly name: string;
  readonly level: number;
  readonly profession: string;
  readonly map: string;
  readonly presence: string;
  readonly attributes: readonly StatRow[];
  readonly equipment: readonly ItemRow[];
  readonly bag: readonly ItemRow[];
  readonly vaultEquipmentCount: number | undefined;
  readonly warehouse: readonly ItemRow[];
  readonly friends: readonly FriendRow[];
  /** PK 模式 0 和平 / 1 切磋 / 2 仇杀 and its label. */
  readonly pkMode: number;
  readonly pkModeLabel: string;
  /** PK 值 and its name tier (白名 / 浅红名 / 红名 / 深红名). */
  readonly pkValue: number;
  readonly pkTier: string;
  /** Seconds left of a PK exit countdown (0: none). */
  readonly logoutCountdown: number;
}

export interface Choice {
  readonly value: number;
  readonly label: string;
  readonly description: string;
}

/** 创建角色: 门派/性别 text choices and the shared name limits (GBK bytes). */
export interface CharacterCreate {
  readonly name: string;
  readonly profession: number;
  readonly gender: number;
  readonly archetype: string;
  readonly professions: readonly Choice[];
  readonly genders: readonly Choice[];
  readonly nameMinBytes: number;
  readonly nameMaxBytes: number;
  readonly nameBytes: number;
}

export interface AppSnapshot {
  readonly screen: ScreenId;
  readonly status: string;
  readonly account: string;
  readonly rememberAccount: boolean;
  readonly rememberLogin: boolean;
  readonly characters: readonly CharacterRow[];
  readonly selected: number;
  readonly canCreateCharacter: boolean;
  readonly create: CharacterCreate | null;
  readonly sheet: Sheet | null;
  readonly play: Play | null;
}

export const emptySnapshot: AppSnapshot = {
  screen: Screen.Login,
  status: '',
  account: '',
  rememberAccount: true,
  rememberLogin: true,
  characters: [],
  selected: 0,
  canCreateCharacter: false,
  create: null,
  sheet: null,
  play: null,
};

function sheet(value: SheetView): Sheet {
  return take(value, (s) => ({
    name: s.name,
    level: s.level,
    profession: s.profession,
    map: s.map,
    presence: s.presence,
    attributes: s.attributes.map((row) => take(row, (r) => ({ label: r.label, value: r.value }))),
    equipment: s.equipment.map(item),
    bag: s.bag.map(item),
    vaultEquipmentCount: s.vault_equipment_count,
    warehouse: s.warehouse.map(item),
    friends: s.friends.map((row) => take(row, (r) => ({ name: r.name, presence: r.presence }))),
    pkMode: s.pk_mode,
    pkModeLabel: s.pk_mode_label,
    pkValue: s.pk_value,
    pkTier: s.pk_tier,
    logoutCountdown: s.logout_countdown,
  }));
}

function create(value: CharacterCreateView): CharacterCreate {
  const choice = (row: { value: number; label: string; description: string; free(): void }) =>
    take(row, (c) => ({ value: c.value, label: c.label, description: c.description }));
  return take(value, (c) => ({
    name: c.name,
    profession: c.profession,
    gender: c.gender,
    archetype: c.archetype,
    professions: c.professions.map(choice),
    genders: c.genders.map(choice),
    nameMinBytes: c.name_min_bytes,
    nameMaxBytes: c.name_max_bytes,
    nameBytes: c.name_bytes,
  }));
}

export function toSnapshot(view: AppView): AppSnapshot {
  return take(view, (v) => {
    const own = v.sheet;
    const play = v.play;
    const creating = v.create;
    return {
      screen: v.screen as ScreenId,
      status: v.status,
      account: v.account,
      rememberAccount: v.remember_account,
      rememberLogin: v.remember_login,
      characters: v.characters.map((row) =>
        take(row, (r) => ({ name: r.name, level: r.level, archetype: r.archetype, map: r.map })),
      ),
      selected: v.selected,
      canCreateCharacter: v.can_create_character,
      create: creating ? create(creating) : null,
      sheet: own ? sheet(own) : null,
      play: play ? toPlay(play) : null,
    };
  });
}
