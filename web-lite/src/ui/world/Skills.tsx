import { useState } from 'preact/hooks';
import type { SceneView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { IconCanvas } from './IconCanvas';
import { Sheet } from './Sheets';

/** 技能: learned skills with 升级 and quickbar placement (F1–F10; the view's `quick_slot` is 1-based, 0 = not placed). */
export function SkillsSheet({ driver, scene, onClose }: { driver: GameDriver; scene: SceneView; onClose: () => void }) {
  const [placing, setPlacing] = useState<string | null>(null);
  const skills = scene.skills;
  return (
    <Sheet name="skills" title={`技能 · ${skills.length}`} onClose={onClose}>
      {skills.length === 0 && <p class="meta">还没有学会技能</p>}
      {skills.map((skill) => (
        <div key={skill.id} class="list row" data-skill={skill.id} style={{ flexDirection: 'row', alignItems: 'center', gap: '8px' }}>
          <span class="slot"><IconCanvas iconKey={`skill:${skill.id}`} label={skill.name} /></span>
          <span style={{ flex: 1 }}>
            <span class="name">{skill.name}</span>
            <span class="meta"> {skill.level}级{skill.passive ? ' · 被动' : ` · 法力${skill.mana_cost}`}{skill.quick_slot > 0 ? ` · F${skill.quick_slot}` : ''}</span>
          </span>
          <button class="chip" data-action="upgrade-skill" onClick={() => driver.act((f) => f.upgrade_skill(skill.id))}>升级</button>
          {!skill.passive && (
            <button class={placing === skill.id ? 'chip on' : 'chip'} data-action="place-skill" onClick={() => setPlacing(placing === skill.id ? null : skill.id)}>
              {skill.quick_slot > 0 ? '换位' : '放入'}
            </button>
          )}
        </div>
      ))}
      {placing && (
        <div class="quest" data-quick-picker>
          <p class="meta">放到快捷栏哪一格？</p>
          <div class="choices">
            {Array.from({ length: 10 }, (_, slot) => (
              <button key={slot} class="chip" data-quick-target={slot} onClick={() => { driver.act((f) => f.quick_bar_assign(placing, slot)); setPlacing(null); }}>
                F{slot + 1}{scene.quick_skills[slot] ? '·' : ''}
              </button>
            ))}
            <button class="chip" data-action="clear-quick" onClick={() => { driver.act((f) => f.clear_quick_skill(placing)); setPlacing(null); }}>移出快捷栏</button>
          </div>
        </div>
      )}
    </Sheet>
  );
}

const STATS = ['力量', '敏捷', '体质', '灵力'];

/** 属性加点: spend unassigned points (`base_pts`) one or five at a time. */
export function StatPoints({ driver, scene }: { driver: GameDriver; scene: SceneView }) {
  const free = scene.player.base_pts;
  if (!free) return null;
  return (
    <div class="quest" data-stat-points>
      <header><b>可分配属性点</b><span class="meta">{free}</span></header>
      <div class="choices">
        {STATS.map((name, stat) => (
          <span key={name} class="choices">
            <button class="chip" data-stat={stat} onClick={() => driver.act((f) => f.allocate_points(stat, 1))}>{name} +1</button>
            {free >= 5 && <button class="chip" data-stat5={stat} onClick={() => driver.act((f) => f.allocate_points(stat, 5))}>+5</button>}
          </span>
        ))}
      </div>
    </div>
  );
}
