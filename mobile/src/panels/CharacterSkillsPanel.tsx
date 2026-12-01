// Seeded from the v0814 Android client (landscape panel); ported to Preact against the live facade.
// Landscape character attributes and skills panel, with the quick-bar editor
// of docs/mobile-redesign.md §6.3: 装配 asks which of F1..F10 to bind
// (`quick_bar_assign`, the server's m_QuickSkill), 卸下 clears a bound skill.

import { useState } from 'preact/hooks';
import type { GameDriver, Snapshot } from '../app/driver';
import { localNotice } from '../ui/world/notice';
import { SkillIcon } from './Icon';

export interface CharacterSkillsPanelProps {
  driver: GameDriver;
  snap: Snapshot;
  onClose: () => void;
}

const STAT_BTNS = [
  { idx: 0, label: '力量' },
  { idx: 1, label: '敏捷' },
  { idx: 2, label: '体质' },
  { idx: 3, label: '灵力' },
];

// The touch HUD shows F1..F4, and 攻击 cycles them (the facade's auto attack).
const QUICK_SLOTS = 4;

export function CharacterSkillsPanel({ driver, snap, onClose }: CharacterSkillsPanelProps) {
  const sheet = snap.view.sheet;
  const scene = snap.scene;
  const [picking, setPicking] = useState('');

  const basePts = scene?.player.base_pts ?? 0;
  const attrs = sheet?.attributes ?? [];
  const skills = scene?.skills ?? [];
  const quick = scene?.quick_skills ?? [];
  const nameOf = (id: string) => skills.find((s) => s.id === id)?.name ?? '';
  const pickingSkill = skills.find((s) => s.id === picking);

  return (
    <div className="panel-backdrop" data-panel="character" onClick={onClose}>
      <div className="panel-window ti-sheet" onClick={(e) => e.stopPropagation()}>
        <div className="panel-header">
          <div className="panel-title-group">
            <span className="panel-title">角色与武学</span>
            <span className="tabular" style={{ fontSize: 11.5, color: 'var(--accent-sage)' }}>
              {sheet ? `${sheet.name} · ${sheet.profession} · ${sheet.level}级 · ` : ''}剩余潜能点：{basePts}
            </span>
          </div>
          <button type="button" className="panel-close" data-action="close-panel" aria-label="关闭" onClick={onClose}>
            ×
          </button>
        </div>

        <div className="panel-body">
          {/* Left: stat allocation (pinned visible on landscape) + attributes */}
          <div className="scroll-col" style={{ width: 268, flexShrink: 0, display: 'flex', flexDirection: 'column', gap: 8 }}>
            {basePts > 0 && (
              <div className="ti-card" style={{ padding: 9, display: 'flex', flexDirection: 'column', gap: 6 }}>
                <div style={{ fontSize: 11, color: 'var(--ink-secondary)', fontWeight: 600 }}>快捷属性加点</div>
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, 1fr)', gap: 6 }}>
                  {STAT_BTNS.map((st) => (
                    <button
                      key={st.idx}
                      type="button"
                      className="ti-btn ti-btn-sage"
                      data-allocate={st.idx}
                      style={{ height: 36, fontSize: 12 }}
                      onClick={() => driver.act((f) => f.allocate_points(st.idx, 1))}
                    >
                      +1 {st.label}
                    </button>
                  ))}
                </div>
              </div>
            )}
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 5 }}>
              {attrs.map((a, idx) => (
                <div key={idx} className="ti-card" style={{ padding: '6px 9px' }}>
                  <div style={{ fontSize: 10, color: 'var(--ink-secondary)' }}>{a.label}</div>
                  <div className="tabular" style={{ fontWeight: 700, fontSize: 12, marginTop: 1 }}>{a.value}</div>
                </div>
              ))}
            </div>
          </div>

          {/* Right: learned skills and the quick-bar editor */}
          <div className="scroll-col" style={{ flex: 1, display: 'flex', flexDirection: 'column', gap: 7 }}>
            {pickingSkill ? (
              <div className="ti-card" data-slot-picker={pickingSkill.id} style={{ padding: 10, display: 'flex', flexDirection: 'column', gap: 8 }}>
                <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                  <span style={{ fontWeight: 700 }}>把「{pickingSkill.name}」装配到</span>
                  <button type="button" className="ti-btn" data-action="cancel-pick" onClick={() => setPicking('')}>
                    取消
                  </button>
                </div>
                <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, 1fr)', gap: 6 }}>
                  {Array.from({ length: QUICK_SLOTS }, (_, slot) => {
                    const bound = quick[slot] ?? '';
                    return (
                      <button
                        key={slot}
                        type="button"
                        className={`ti-btn ${bound === pickingSkill.id ? 'ti-btn-sage' : ''}`}
                        data-pick-slot={slot}
                        style={{ height: 48, flexDirection: 'column', gap: 1, padding: '0 4px', borderRadius: 10 }}
                        onClick={() => {
                          driver.act((f) => {
                            f.quick_bar_assign(pickingSkill.id, slot);
                          });
                          setPicking('');
                        }}
                      >
                        <span className="tabular" style={{ fontSize: 11 }}>F{slot + 1}</span>
                        <span style={{ fontSize: 10, color: 'var(--ink-secondary)', fontWeight: 400 }}>
                          {bound ? nameOf(bound).slice(0, 4) || '已占用' : '空'}
                        </span>
                      </button>
                    );
                  })}
                </div>
              </div>
            ) : (
              <div style={{ fontSize: 11.5, color: 'var(--ink-secondary)', fontWeight: 600 }}>已学武学技能</div>
            )}
            {skills.length === 0 && <div style={{ fontSize: 12, color: 'var(--ink-muted)' }}>尚未学会任何技能</div>}
            {skills.map((sk) => (
              <div
                key={sk.id}
                className="ti-card"
                data-skill={sk.id}
                style={{ padding: '9px 12px', display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 8 }}
              >
                <div style={{ display: 'flex', alignItems: 'center', gap: 9, minWidth: 0 }}>
                  <span className="skill-icon">
                    <SkillIcon skillId={sk.id} name={sk.name} size={30} />
                  </span>
                  <div style={{ minWidth: 0 }}>
                    <div style={{ fontWeight: 700 }}>
                      {sk.name} <span className="tabular" style={{ color: 'var(--accent-sand)', fontSize: 11 }}>Lv.{sk.level}</span>
                    </div>
                    <div className="tabular" style={{ fontSize: 11, color: 'var(--ink-secondary)', marginTop: 2 }}>
                      {sk.passive ? '被动' : `真气 ${sk.mana_cost}`}
                      {sk.cooldown > 0 ? ` · 冷却 ${sk.cooldown}s` : ''}
                      {sk.quick_slot > 0 ? ` · F${sk.quick_slot}` : ''}
                    </div>
                  </div>
                </div>
                <div style={{ display: 'flex', gap: 5, flexShrink: 0 }}>
                  <button type="button" className="ti-btn" data-action="upgrade-skill" onClick={() => driver.act((f) => f.upgrade_skill(sk.id))}>
                    升级
                  </button>
                  {sk.quick_slot > 0 && (
                    <button type="button" className="ti-btn" data-action="clear-quick" onClick={() => driver.act((f) => f.clear_quick_skill(sk.id))}>
                      卸下
                    </button>
                  )}
                  {/* A skill the source skill window will not pick up (life, passive,
                      level 0) answers 装配 with that window's notice instead. */}
                  <button
                    type="button"
                    className={`ti-btn ${sk.pick_refusal ? 'ti-btn-muted' : 'ti-btn-primary'}`}
                    data-action="assign-quick"
                    data-pick-refusal={sk.pick_refusal || undefined}
                    onClick={() => (sk.pick_refusal ? localNotice(sk.pick_refusal) : setPicking(sk.id))}
                  >
                    装配
                  </button>
                </div>
              </div>
            ))}
          </div>
        </div>
      </div>
    </div>
  );
}
