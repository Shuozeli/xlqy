// Computer controls: matches the PC client (`client/src/game_render/input/hotkeys.rs`).
// Arrow keys drive continuous walking (WASD are PC window keys: W 附近, A 角色, S 技能, D 队伍).

const AXES: Record<string, [number, number]> = {
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
};

export type MenuKey =
  | 'bag' | 'character' | 'skills' | 'tasks' | 'afk' | 'social'
  | 'workshop' | 'mailbox' | 'welfare' | 'log' | 'ranking' | 'vending'
  | 'v3' | 'chat' | 'map' | 'help';

export type KeyCommand =
  | { kind: 'skill'; slot: number }
  | { kind: 'item'; slot: number }
  | { kind: 'menu'; key: MenuKey; tab?: string }
  | { kind: 'chat-channel'; channel: number }
  | { kind: 'toggle-afk' }
  | { kind: 'mount' }
  | { kind: 'sit' }
  | { kind: 'cash-shop' }
  | { kind: 'pickup' }
  | { kind: 'close' };

const MENU: Record<string, { key: MenuKey; tab?: string }> = {
  KeyA: { key: 'character' },
  KeyE: { key: 'bag' },
  KeyS: { key: 'skills' },
  KeyT: { key: 'tasks', tab: 'log' },
  KeyY: { key: 'tasks', tab: 'offers' },
  KeyF: { key: 'social', tab: 'friends' },
  KeyD: { key: 'social', tab: 'team' },
  KeyP: { key: 'social', tab: 'guild' },
  KeyW: { key: 'social', tab: 'nearby' },
  KeyR: { key: 'social', tab: 'nearby' },
  KeyB: { key: 'vending' },
  KeyL: { key: 'workshop' },
  KeyJ: { key: 'log' },
  KeyV: { key: 'chat' },
  KeyM: { key: 'map', tab: 'overview' },
  KeyN: { key: 'map', tab: 'npcs' },
  KeyK: { key: 'afk' },
  KeyH: { key: 'help' },
  KeyO: { key: 'help' },
  Enter: { key: 'chat' },
};

/** Unit run vector of the held keys, null when none (or they cancel out). */
export function heldVector(held: ReadonlySet<string>): [number, number] | null {
  let x = 0;
  let y = 0;
  for (const code of held) {
    const axis = AXES[code];
    if (axis) {
      x += axis[0];
      y += axis[1];
    }
  }
  x = Math.sign(x);
  y = Math.sign(y);
  const length = Math.hypot(x, y);
  return length === 0 ? null : [x / length, y / length];
}

export const isRunKey = (code: string): boolean => code in AXES;

/** The one-shot command of a key (matching PC hotkeys.rs); undefined for unused keys. */
export function keyCommand(code: string, mods?: { ctrlKey?: boolean; altKey?: boolean }): KeyCommand | undefined {
  if (mods?.ctrlKey && !mods?.altKey) {
    return code === 'KeyK' ? { kind: 'toggle-afk' } : undefined;
  }
  if (mods?.altKey && !mods?.ctrlKey) {
    const ch = code.match(/^Digit([1-6])$/);
    return ch ? { kind: 'chat-channel', channel: Number(ch[1]) - 1 } : undefined;
  }
  if (mods?.ctrlKey || mods?.altKey) return undefined;
  const skill = code.match(/^F([1-9]|10)$/);
  if (skill) return { kind: 'skill', slot: Number(skill[1]) - 1 };
  const item = code.match(/^Digit([1-5])$/);
  if (item) return { kind: 'item', slot: Number(item[1]) - 1 };
  if (code in MENU) return { kind: 'menu', ...MENU[code] };
  if (code === 'Space') return { kind: 'pickup' };
  if (code === 'KeyQ') return { kind: 'mount' };
  if (code === 'KeyZ') return { kind: 'sit' };
  if (code === 'KeyG') return { kind: 'cash-shop' };
  if (code === 'Escape') return { kind: 'close' };
  return undefined;
}

/** Listen until the returned function runs. Typing in a field never plays. */
export function listenKeys(onVector: (v: [number, number] | null) => void, onCommand: (command: KeyCommand) => void): () => void {
  const held = new Set<string>();
  const release = () => {
    if (held.size === 0) return;
    held.clear();
    onVector(null);
  };
  const down = (event: KeyboardEvent) => {
    if (event.metaKey || event.isComposing) return;
    const target = event.target as HTMLElement | null;
    if (target?.closest?.('input, textarea, select')) return;
    if (!event.ctrlKey && !event.altKey && isRunKey(event.code)) {
      event.preventDefault();
      if (!held.has(event.code)) {
        held.add(event.code);
        onVector(heldVector(held));
      }
      return;
    }
    const command = keyCommand(event.code, { ctrlKey: event.ctrlKey, altKey: event.altKey });
    if (!command) return;
    event.preventDefault();
    if (!event.repeat) onCommand(command);
  };
  const up = (event: KeyboardEvent) => {
    if (held.delete(event.code)) onVector(heldVector(held));
  };
  window.addEventListener('keydown', down);
  window.addEventListener('keyup', up);
  window.addEventListener('blur', release);
  return () => {
    window.removeEventListener('keydown', down);
    window.removeEventListener('keyup', up);
    window.removeEventListener('blur', release);
    release();
  };
}
