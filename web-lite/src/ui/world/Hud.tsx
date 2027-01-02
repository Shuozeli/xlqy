import type { SceneView, SheetView } from '../../generated/facade/xlqy_web_facade.js';
import { IconCanvas } from './IconCanvas';

const pct = (value: number, max: number) => `${max > 0 ? Math.max(0, Math.min(100, (value / max) * 100)) : 0}%`;

export interface HudProps {
  scene: SceneView;
  sheet: SheetView | undefined;
  target: { name: string; hp: number; hpMax: number } | null;
  currentSkill: number;
  onSkill: (slot: number) => void;
  onItem: (slot: number) => void;
  onStatus: () => void;
  onMap: () => void;
}

export function Hud({ scene, sheet, target, currentSkill, onSkill, onItem, onStatus, onMap }: HudProps) {
  const p = scene.player;
  const skillById = new Map(scene.skills.map((s) => [s.id, s]));
  const itemBySlot = new Map(scene.quick_items.map((q) => [q.slot, q]));
  return (
    <>
      <button class="status-card" data-hud="status" onClick={onStatus}>
        <div class="who">
          <b>{p.level}</b>
          <span>{sheet?.name ?? ''}</span>
          {p.mounted && <span class="mount-badge" data-hud="mounted">骑</span>}
        </div>
        <div class="bar life"><i style={{ width: pct(p.life, p.life_max) }} /><span>{p.life}/{p.life_max}</span></div>
        <div class="bar mana"><i style={{ width: pct(p.mana, p.mana_max) }} /><span>{p.mana}/{p.mana_max}</span></div>
        <div class="bar exp"><i style={{ width: expWidth(p.exp_text) }} /></div>
      </button>
      <button class="map-pill" data-hud="map" onClick={onMap}>
        {sheet?.map ?? ''} ({Math.round(p.x / 64)},{Math.round(p.y / 32)})
      </button>
      {target && (
        <div class="target-card" data-hud="target">
          <div>{target.name}</div>
          <div class="bar life"><i style={{ width: pct(target.hp, target.hpMax) }} /></div>
        </div>
      )}
      <div class="skills" data-hud="skills">
        {Array.from({ length: 10 }, (_, slot) => {
          const id = scene.quick_skills[slot] ?? '';
          const skill = id ? skillById.get(id) : undefined;
          return (
            <button key={slot} class={slot === currentSkill ? 'slot current' : 'slot'} data-skill-slot={slot} onClick={() => onSkill(slot)}>
              {skill ? <IconCanvas iconKey={`skill:${skill.id}`} label={skill.name} /> : `F${slot + 1}`}
              {skill && skill.cooldown > 0 && <i class="cd" style={{ height: `${Math.min(100, skill.cooldown * 10)}%` }} />}
            </button>
          );
        })}
      </div>
      <div class="items" data-hud="items">
        {Array.from({ length: 5 }, (_, slot) => {
          const item = itemBySlot.get(slot);
          return (
            <button key={slot} class="slot" data-item-slot={slot} onClick={() => onItem(slot)}>
              {item ? <IconCanvas iconKey={`item:${item.icon_id || item.name}`} label={item.name} /> : `${slot + 1}`}
              {item && item.quantity > 1 && <span class="qty">{item.quantity}</span>}
            </button>
          );
        })}
      </div>
    </>
  );
}

/** "123/456" (or "45%") -> bar width. */
function expWidth(text: string): string {
  const percent = text.match(/([\d.]+)\s*%/);
  if (percent) return `${Math.min(100, Number(percent[1]))}%`;
  const ratio = text.match(/(\d+)\s*\/\s*(\d+)/);
  return ratio ? pct(Number(ratio[1]), Number(ratio[2])) : '0%';
}
