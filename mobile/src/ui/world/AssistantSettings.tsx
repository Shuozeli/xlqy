import { useState } from 'preact/hooks';
import type { AssistantConfigView, SceneView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';

/**
 * 仙侣助手 settings, the source assistant's own configuration: activities,
 * 自动逃跑, attack skills (quick slots F1..F10 with an interval) and the name
 * filters per activity. Saved to the server with 保存.
 */
export function AssistantSettings({ driver, config, scene, defaultOpen = false }: { driver: GameDriver; config: AssistantConfigView; scene: SceneView; defaultOpen?: boolean }) {
  const [open, setOpen] = useState(defaultOpen);
  if (!config.synchronized) return <p class="meta">正在同步挂机设置…</p>;
  const skillName = (quick: number) => scene.skills.find((s) => s.id === scene.quick_skills[quick])?.name ?? `F${quick + 1}`;
  const nearby = [...new Set(scene.entities.filter((e) => e.kind === 'enemy').map((e) => e.name))].slice(0, 8);
  const filters = config.pages.filters;
  return (
    <article class="quest" data-afk="settings">
      <header>
        <b>挂机设置</b>
        <button class="chip" data-action="settings-toggle" onClick={() => setOpen(!open)}>{open ? '收起' : '展开'}</button>
      </header>
      {open && (
        <>
          <div class="choices">
            {config.activities.map((a) => (
              <button key={a.key} class={a.on ? 'chip on' : 'chip'} data-activity={a.label} onClick={() => driver.act((f) => f.assistant_set_activity(Number(a.key), !a.on))}>
                {a.label}
              </button>
            ))}
            <button class={config.escape_enabled ? 'chip on' : 'chip'} data-action="escape" onClick={() => driver.act((f) => f.assistant_set_escape(!config.escape_enabled))}>
              自动逃跑
            </button>
          </div>
          <p class="meta">攻击技能（快捷栏）</p>
          {config.attack_slots.map((slot, index) => (
            <div key={index} class="choices" data-attack-slot={index}>
              <select
                value={slot.quick}
                data-attack-quick={index}
                onChange={(e) => driver.act((f) => f.assistant_set_skill_slot(false, index, Number(e.currentTarget.value)))}
              >
                <option value={-1}>空</option>
                {scene.quick_skills.map((id, quick) => (id ? <option key={quick} value={quick}>{skillName(quick)}</option> : null))}
              </select>
              <select
                value={slot.interval_seconds}
                data-attack-interval={index}
                onChange={(e) => driver.act((f) => f.assistant_set_skill_interval(false, index, Number(e.currentTarget.value)))}
              >
                {[0, 1, 2, 3, 5, 8, 10].map((s) => <option key={s} value={s}>{s ? `${s}秒` : '不限'}</option>)}
              </select>
            </div>
          ))}
          {filters.map((group) => (
            <FilterGroup key={group.activity} driver={driver} activity={group.activity} title={group.title} enabled={group.enabled} lines={group.lines} nearby={nearby} />
          ))}
          {config.problem && <p class="status">{config.problem}</p>}
          {config.feedback && <p class="meta" data-settings-feedback>{config.feedback}</p>}
          <button class="primary" data-action="settings-save" disabled={!config.can_save || config.saving} onClick={() => driver.act((f) => f.assistant_save())}>
            {config.saving ? '保存中…' : config.dirty ? '保存设置' : '已保存'}
          </button>
        </>
      )}
    </article>
  );
}

function FilterGroup(props: { driver: GameDriver; activity: number; title: string; enabled: boolean; lines: string; nearby: string[] }) {
  const { driver, activity, title, enabled, lines, nearby } = props;
  const [typed, setTyped] = useState('');
  const names = lines.split('\n').map((l) => l.trim()).filter(Boolean);
  const toggleName = (name: string) => {
    const next = names.includes(name) ? names.filter((n) => n !== name) : [...names, name];
    driver.act((f) => f.assistant_set_filter_lines(activity, next.join('\n')));
  };
  return (
    <div data-filter={activity}>
      <div class="choices">
        <button class={enabled ? 'chip on' : 'chip'} data-filter-enabled={activity} onClick={() => driver.act((f) => f.assistant_set_filter_enabled(activity, !enabled))}>
          {title}：只打名单
        </button>
      </div>
      {enabled && (
        <div class="choices">
          {[...new Set([...names, ...nearby])].map((name) => (
            <button key={name} class={names.includes(name) ? 'chip on' : 'chip'} data-filter-name={name} onClick={() => toggleName(name)}>
              {name}
            </button>
          ))}
          <form
            class="choices"
            onSubmit={(e) => {
              e.preventDefault();
              if (typed.trim() && !names.includes(typed.trim())) toggleName(typed.trim());
              setTyped('');
            }}
          >
            <input class="chip" name={`filter-add-${activity}`} placeholder="输入怪名" value={typed} onInput={(e) => setTyped(e.currentTarget.value)} />
            <button class="chip" type="submit" data-filter-add={activity}>添加</button>
          </form>
        </div>
      )}
    </div>
  );
}
