// In-world menu and panels (docs/mobile-redesign.md §6.4, M3).
//
// The menu row opens one panel at a time; panels are modal sheets over the
// world. Windows the server opens (equipment progression, the warehouse)
// show by themselves. Panels re-render at most every PANEL_FRAME_MS from the
// facade revisions, not on every server frame, and the world never
// re-renders through Preact. Back (the Android shell's `__xlqyHandleBack`, or
// Escape in a browser) closes the top sheet first.

import { memo } from 'preact/compat';
import { useEffect, useRef, useState } from 'preact/hooks';
import type { GameDriver, Snapshot } from '../../app/driver';
import { BagEquipPanel } from '../../panels/BagEquipPanel';
import { CharacterSkillsPanel } from '../../panels/CharacterSkillsPanel';
import { DailyHubPanel } from '../../panels/DailyHubPanel';
import { EquipmentModals } from '../../panels/EquipmentModals';
import { MailboxPanel } from '../../panels/MailboxPanel';
import { SettingsPanel, SocialChatPanel } from '../../panels/SocialSettingsPanels';
import { TaskLogPanel } from '../../panels/TaskLogPanel';
import { WarehousePanel } from '../../panels/WarehousePanel';
import { WorldMapPanel } from '../../panels/WorldMapPanel';
import '../../panels/titanium.css';
import { AssistantPanel } from './AssistantPanel';
import { MailboxButton, type MailboxBadge } from './MailboxButton';

export type PanelKey = 'bag' | 'character' | 'tasks' | 'social' | 'map' | 'daily' | 'mailbox' | 'afk' | 'settings';

/**
 * The top-right menu row, in order. 地图 opens from the map pill, 挂机 from
 * its own button. 邮箱 is an icon button (MailboxButton) that blinks while
 * rewards wait; seven 44 px buttons fit beside the centred map pill at
 * 915-923 CSS px landscape.
 */
export const MENU: readonly { key: PanelKey; label: string }[] = [
  { key: 'bag', label: '背包' },
  { key: 'character', label: '角色' },
  { key: 'tasks', label: '任务' },
  { key: 'social', label: '社交' },
  { key: 'daily', label: '日常' },
  { key: 'mailbox', label: '邮箱' },
  { key: 'settings', label: '设置' },
];

/** Panels redraw at most 10 times per second (§6.4). */
export const PANEL_FRAME_MS = 100;

/** The driver's snapshot, re-read at most every `frameMs` after a facade revision. */
export function useThrottledSnapshot(driver: GameDriver, frameMs = PANEL_FRAME_MS): Snapshot {
  const [snap, setSnap] = useState(driver.snapshot);
  useEffect(() => {
    let timer = 0;
    let last = -Infinity;
    const flush = () => {
      timer = 0;
      last = performance.now();
      setSnap(driver.snapshot);
    };
    const unsubscribe = driver.subscribe(() => {
      if (timer) return;
      // The first change after a quiet spell (a tap) shows at once.
      timer = window.setTimeout(flush, Math.max(0, frameMs - (performance.now() - last)));
    });
    return () => {
      unsubscribe();
      if (timer) window.clearTimeout(timer);
    };
  }, [driver, frameMs]);
  return snap;
}

export function MenuBar({ onOpen, mailbox }: { onOpen: (key: PanelKey) => void; mailbox?: MailboxBadge }) {
  return (
    <nav class="t-menu" data-hud="menu">
      {MENU.map((m) =>
        m.key === 'mailbox' ? (
          <MailboxButton key={m.key} mailbox={mailbox} onOpen={() => onOpen(m.key)} />
        ) : (
          <button key={m.key} type="button" data-menu={m.key} onClick={() => onOpen(m.key)}>
            {m.label}
          </button>
        ),
      )}
    </nav>
  );
}

/** 挂机 and 上马/下马 beside the stick (§6.4). */
export function QuickModes({ afkOn, mounted, onAfk, onMount }: { afkOn: boolean; mounted: boolean; onAfk: () => void; onMount: () => void }) {
  return (
    <div class="t-modes" data-hud="modes">
      <button type="button" class={afkOn ? 'on' : ''} data-menu="afk" onClick={onAfk}>
        挂机
      </button>
      <button type="button" data-menu="mount" onClick={onMount}>
        {mounted ? '下马' : '上马'}
      </button>
    </div>
  );
}

export interface PanelHostProps {
  driver: GameDriver;
  open: PanelKey | null;
  onClose: () => void;
  /** Frame rate and renderer status for 设置. */
  readStatus: () => { fps: number; status: string };
}

/** The open menu panel, plus the windows the server opens. */
export const PanelHost = memo(function PanelHost({ driver, open, onClose, readStatus }: PanelHostProps) {
  const snap = useThrottledSnapshot(driver);
  const scene = snap.scene;
  const serverWindow = Boolean(scene && (scene.inlay.open || scene.recycle.open || scene.refine.open || scene.upgrade.open));
  const warehouse = snap.view.play?.warehouse_open ?? false;
  const props = { driver, snap, onClose };
  return (
    <>
      {open === 'bag' && <BagEquipPanel {...props} />}
      {open === 'character' && <CharacterSkillsPanel {...props} />}
      {open === 'tasks' && <TaskLogPanel {...props} />}
      {open === 'social' && <SocialChatPanel {...props} />}
      {open === 'map' && <WorldMapPanel {...props} />}
      {open === 'daily' && <DailyHubPanel {...props} />}
      {open === 'mailbox' && <MailboxPanel {...props} />}
      {open === 'afk' && <AssistantPanel {...props} />}
      {open === 'settings' && <SettingsPanel driver={driver} readStatus={readStatus} onClose={onClose} />}
      {warehouse && <WarehousePanel driver={driver} snap={snap} onClose={() => {}} />}
      {serverWindow && <EquipmentModals driver={driver} snap={snap} />}
    </>
  );
});

/**
 * The back action, top sheet first: an equipment window, the open panel, the
 * warehouse, the shop, then the dialogue. Returns whether it closed anything
 * (false lets the Android shell ask 再按一次退出).
 */
export function closeTopSheet(driver: GameDriver, open: PanelKey | null, closePanel: () => void): boolean {
  const { scene, view } = driver.snapshot;
  if (scene?.inlay.open) return act(driver, (f) => f.inlay_close());
  if (scene?.recycle.open) return act(driver, (f) => f.recycle_close());
  if (scene?.refine.open) return act(driver, (f) => f.refine_close());
  if (scene?.upgrade.open) return act(driver, (f) => f.upgrade_close());
  if (open) {
    closePanel();
    return true;
  }
  const play = view.play;
  if (play?.warehouse_open || play?.shop) return act(driver, (f) => f.close_panel());
  if (play?.dialogue) return act(driver, (f) => f.dialogue_close());
  return false;
}

function act(driver: GameDriver, run: Parameters<GameDriver['act']>[0]): true {
  driver.act(run);
  return true;
}

/** Install `window.__xlqyHandleBack` (Android back) and Escape while mounted. */
export function useBackHandler(handler: () => boolean): void {
  const current = useRef(handler);
  current.current = handler;
  useEffect(() => {
    const back = () => current.current();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape' && back()) e.preventDefault();
    };
    const w = window as Window & { __xlqyHandleBack?: () => boolean };
    w.__xlqyHandleBack = back;
    window.addEventListener('keydown', onKey);
    return () => {
      if (w.__xlqyHandleBack === back) delete w.__xlqyHandleBack;
      window.removeEventListener('keydown', onKey);
    };
  }, []);
}
