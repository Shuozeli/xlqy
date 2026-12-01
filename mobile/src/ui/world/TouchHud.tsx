// Landscape touch HUD (docs/mobile-redesign.md §6.3-§6.4): the virtual stick,
// the 攻击 button, F1..F10 with live cooldowns and the local verdict, the
// status and target cards. Every control forwards to facade API v2; the
// rules (re-aim, stop-then-cast, refusals) run in Rust.

import { useEffect, useRef, useState } from 'preact/hooks';
import type { CombatView, QuickSlotView, SceneView, SheetView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { localNotice } from './notice';
import { ItemIcon, SkillIcon } from '../../panels/Icon';

const pct = (value: number, max: number) => `${max > 0 ? Math.max(0, Math.min(100, (value / max) * 100)) : 0}%`;

/** combat_view() on every facade revision and every 100 ms (cooldowns count down between pushes). */
export function useCombat(driver: GameDriver): CombatView | null {
  const [combat, setCombat] = useState<CombatView | null>(() => driver.facade.combat_view() ?? null);
  useEffect(() => {
    let last = '';
    const read = () => {
      const next = driver.facade.combat_view() ?? null;
      // Re-render only when something the HUD shows changed.
      const key = next
        ? `${next.locked_target}|${next.queued_skill}|${next.notices.at(-1)?.seq ?? 0}|${next.slots
          .map((s) => `${s.skill_id}:${Math.ceil(s.cooldown_ms / 100)}:${s.refusal}`).join(',')}|${next.actors.length}`
        : '';
      if (key === last) {
        next?.free();
        return;
      }
      last = key;
      // The replaced view is released by wasm-bindgen's FinalizationRegistry.
      setCombat(next);
    };
    const unsubscribe = driver.subscribe(read);
    const timer = window.setInterval(read, 100);
    return () => {
      unsubscribe();
      window.clearInterval(timer);
    };
  }, [driver]);
  return combat;
}

/** Each new typed hero notice (local or server refusal) as a toast. */
export function useHeroNotices(combat: CombatView | null): void {
  const seen = useRef(-1);
  useEffect(() => {
    if (!combat) return;
    const newest = combat.notices.at(-1)?.seq ?? 0;
    if (seen.current < 0) {
      seen.current = newest;
      return;
    }
    for (const n of combat.notices) if (n.seq > seen.current) localNotice(n.text);
    seen.current = Math.max(seen.current, newest);
  }, [combat]);
}

export function StatusCard({ scene, sheet, onOpen }: { scene: SceneView; sheet: SheetView | undefined; onOpen: () => void }) {
  const p = scene.player;
  return (
    <button type="button" class="t-status" data-hud="status" onClick={onOpen}>
      <div class="who"><b>{p.level}</b><span>{sheet?.name ?? ''}</span></div>
      <div class="bar life"><i style={{ width: pct(p.life, p.life_max) }} /><span>{p.life}/{p.life_max}</span></div>
      <div class="bar mana"><i style={{ width: pct(p.mana, p.mana_max) }} /><span>{p.mana}/{p.mana_max}</span></div>
      <div class="bar exp" data-exp={p.exp_text}><i style={{ width: expWidth(p.exp_text) }} /></div>
    </button>
  );
}

/** "123/456" (or "45%") -> bar width. */
export function expWidth(text: string): string {
  const percent = text.match(/([\d.]+)\s*%/);
  if (percent) return `${Math.min(100, Number(percent[1]))}%`;
  const ratio = text.match(/(\d+)\s*\/\s*(\d+)/);
  return ratio ? pct(Number(ratio[1]), Number(ratio[2])) : '0%';
}

/** Buffs under the status card: name and seconds left; tap shows the hint. */
export function Buffs({ scene }: { scene: SceneView }) {
  if (scene.buffs.length === 0) return null;
  return (
    <div class="t-buffs" data-hud="buffs">
      {scene.buffs.slice(0, 6).map((buff, i) => (
        <button key={`${buff.name}-${i}`} type="button" class="t-buff" data-buff={buff.name} onClick={() => buff.hint && localNotice(buff.hint)}>
          {buff.name.slice(0, 2)}
          {buff.remaining_seconds > 0 && <i>{buff.remaining_seconds >= 60 ? `${Math.ceil(buff.remaining_seconds / 60)}分` : buff.remaining_seconds}</i>}
        </button>
      ))}
    </div>
  );
}

export function TargetCard({ combat }: { combat: CombatView | null }) {
  const id = combat?.locked_target ?? '';
  const target = id ? combat?.actors.find((a) => a.id === id) : undefined;
  if (!target) return null;
  return (
    <div class="t-target" data-hud="target" data-target-id={target.id}>
      <div class="name">{target.name}</div>
      <div class="bar life"><i style={{ width: pct(target.hp, target.hp_max) }} /><span>{target.hp}/{target.hp_max}</span></div>
    </div>
  );
}

/** Held stick: `stick(dx, dy)` while pressed (re-sent every 50 ms), `stick_release()` when let go. */
export function Stick({ driver }: { driver: GameDriver }) {
  const base = useRef<HTMLDivElement>(null);
  const [knob, setKnob] = useState<{ x: number; y: number } | null>(null);
  const held = useRef<{ id: number; dx: number; dy: number; timer: number } | null>(null);

  const aim = (dx: number, dy: number) => driver.act((f) => f.stick(dx, dy, Date.now()));
  const move = (e: PointerEvent) => {
    const el = base.current;
    const h = held.current;
    if (!el || !h || e.pointerId !== h.id) return;
    const r = el.getBoundingClientRect();
    const radius = r.width / 2;
    let dx = (e.clientX - (r.left + radius)) / radius;
    let dy = (e.clientY - (r.top + radius)) / radius;
    const len = Math.hypot(dx, dy);
    if (len > 1) {
      dx /= len;
      dy /= len;
    }
    h.dx = dx;
    h.dy = dy;
    setKnob({ x: dx * radius * 0.6, y: dy * radius * 0.6 });
    aim(dx, dy);
  };
  const release = (e: PointerEvent) => {
    const h = held.current;
    if (!h || e.pointerId !== h.id) return;
    window.clearInterval(h.timer);
    held.current = null;
    setKnob(null);
    driver.act((f) => f.stick_release());
  };
  useEffect(() => () => {
    if (held.current) window.clearInterval(held.current.timer);
  }, []);
  return (
    <div
      ref={base}
      class="t-stick"
      data-hud="stick"
      onPointerDown={(e) => {
        if (held.current) return;
        (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
        const timer = window.setInterval(() => {
          const h = held.current;
          if (h && Math.hypot(h.dx, h.dy) > 0) aim(h.dx, h.dy);
        }, 50);
        held.current = { id: e.pointerId, dx: 0, dy: 0, timer };
        move(e);
      }}
      onPointerMove={move}
      onPointerUp={release}
      onPointerCancel={release}
      onLostPointerCapture={release}
    >
      <i style={knob ? { transform: `translate(${knob.x}px, ${knob.y}px)` } : undefined} />
    </div>
  );
}

function SkillSlot({ slot, queued, onPress }: { slot: QuickSlotView; queued: boolean; onPress: () => void }) {
  const cooling = slot.cooldown_ms > 0 && slot.cooldown_total_ms > 0;
  const deg = cooling ? Math.round(360 * Math.min(1, slot.cooldown_ms / slot.cooldown_total_ms)) : 0;
  const classes = ['t-slot'];
  if (!slot.skill_id) classes.push('empty');
  if (slot.refusal && !cooling) classes.push('refused');
  if (queued) classes.push('queued');
  return (
    <button
      class={classes.join(' ')}
      data-skill-slot={slot.slot}
      data-refusal={slot.refusal}
      data-cooldown-ms={slot.cooldown_ms}
      onPointerDown={(e) => {
        e.preventDefault();
        onPress();
      }}
    >
      {slot.skill_id && <span class="icon-wrap"><SkillIcon skillId={slot.skill_id} name={slot.name} size={34} /></span>}
      <span class="key">F{slot.slot + 1}</span>
      {cooling && <i class="cd" style={{ background: `conic-gradient(rgba(0,0,0,0.68) ${deg}deg, transparent ${deg}deg)` }} />}
      {cooling && <b class="cd-text">{Math.ceil(slot.cooldown_ms / 1000)}</b>}
    </button>
  );
}

/** F1..F4: the skills on the HUD, which 攻击 also cycles in turn. */
export const HUD_SKILL_SLOTS = 4;

export function ActionCluster({ driver, combat }: { driver: GameDriver; combat: CombatView | null }) {
  const slots = (combat?.slots ?? []).slice(0, HUD_SKILL_SLOTS);
  const queued = combat?.queued_skill ?? '';
  return (
    <div class="t-actions" data-hud="actions">
      <div class="t-skills" data-hud="skills">
        {slots.map((slot) => (
          <SkillSlot
            key={slot.slot}
            slot={slot}
            queued={queued !== '' && queued === slot.skill_id}
            onPress={() => driver.act((f) => {
              f.press_skill(slot.slot).free();
            })}
          />
        ))}
      </div>
      {/* One press fights the target to the end: F1..F4 in turn as each is
          ready, a swing while none is (the facade's auto attack). */}
      <button
        class={combat?.auto_attack ? 't-attack on' : 't-attack'}
        data-hud="attack"
        data-auto-attack={combat?.auto_attack ? '1' : undefined}
        onPointerDown={(e) => {
          e.preventDefault();
          driver.act((f) => {
            f.press_attack().free();
          });
        }}
      >
        攻击
      </button>
    </div>
  );
}

export function MapPill({ scene, sheet, onOpen }: { scene: SceneView; sheet: SheetView | undefined; onOpen: () => void }) {
  const p = scene.player;
  return (
    <button type="button" class="t-map" data-hud="map" onClick={onOpen}>
      {sheet?.map ?? ''} ({Math.round(p.x / 64)},{Math.round(p.y / 32)})
    </button>
  );
}

/** Source quick-item slots (`Inventory::QUICK_SLOTS`). */
export const QUICK_ITEM_SLOTS = 5;

/** The five quick-item slots above the skills (§6.3): a tap uses the item. */
export function QuickItems({ driver, scene }: { driver: GameDriver; scene: SceneView }) {
  const bySlot = new Map(scene.quick_items.map((q) => [q.slot, q]));
  return (
    <div class="t-items" data-hud="items">
      {Array.from({ length: QUICK_ITEM_SLOTS }, (_, slot) => {
        const item = bySlot.get(slot);
        return (
          <button
            key={slot}
            type="button"
            class={item ? 't-item' : 't-item empty'}
            data-item-slot={slot}
            onPointerDown={(e) => {
              e.preventDefault();
              if (item) driver.act((f) => f.use_quick_item(slot));
              else localNotice('在背包里选中可使用的物品，点「快捷栏」放进来');
            }}
          >
            {item ? <ItemIcon iconId={item.icon_id} name={item.name} size={32} /> : <span class="key">{slot + 1}</span>}
            {item && item.quantity > 1 && <span class="qty">{item.quantity}</span>}
          </button>
        );
      })}
    </div>
  );
}
