import { useState } from 'preact/hooks';
import type { AssistantConfigView, SceneView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import { resourceLook } from '../../pixel/looks';

const LEARNING_OPTIONS = ['释家技能', '儒家技能', '道家技能', '生活技能'];
const EXCHANGE_OPTIONS = ['谪仙露', '魔魄', '试炼石'];

function SyncNotice() {
  return <p class="meta">正在同步服务端挂机设置…</p>;
}

/** 基本设置 tab — 1:1 desktop PC 仙侣助手: 基本功能 + 学习助手 + 兑换助手. */
export function AssistantBasicTab({ driver, config }: { driver: GameDriver; config: AssistantConfigView }) {
  const [learnIdx, setLearnIdx] = useState(0);
  const [exIdx, setExIdx] = useState(0);
  if (!config.synchronized) return <SyncNotice />;

  const disabled = !config.editable;
  return (
    <div data-afk="settings">
      <article class="quest">
        <header><b>基本功能</b></header>
        <div class="afk-check-grid">
          {config.activities.map((a) => (
            <label key={a.key} class="afk-check" data-activity={a.label}>
              <input
                type="checkbox"
                checked={a.on}
                disabled={disabled}
                onChange={() => driver.act((f) => f.assistant_set_activity(Number(a.key), !a.on))}
              />
              <span>{a.label}</span>
            </label>
          ))}
          <label class="afk-check" data-master="medicine">
            <input
              type="checkbox"
              checked={config.medicine_enabled}
              disabled={disabled}
              onChange={() => driver.act((f) => f.assistant_set_medicine_master(!config.medicine_enabled))}
            />
            <span>自动吃药</span>
          </label>
          <label class="afk-check" data-master="meditation">
            <input
              type="checkbox"
              checked={config.meditation_enabled}
              disabled={disabled}
              onChange={() => driver.act((f) => f.assistant_set_meditation(!config.meditation_enabled))}
            />
            <span>自动打坐</span>
          </label>
          <label class="afk-check" data-master="escape">
            <input
              type="checkbox"
              checked={config.escape_enabled}
              disabled={disabled}
              onChange={() => driver.act((f) => f.assistant_set_escape(!config.escape_enabled))}
            />
            <span>自动逃跑</span>
          </label>
          <label class="afk-check" data-master="chat">
            <input
              type="checkbox"
              checked={config.pages.chat_enabled}
              disabled={disabled}
              onChange={() => driver.act((f) => f.assistant_set_chat(!config.pages.chat_enabled, config.pages.chat_channel, config.pages.chat_interval, config.pages.chat_lines))}
            />
            <span>自动喊话</span>
          </label>
          {config.basics.map((b) => (
            <label key={b.key} class="afk-check" data-basic={b.key}>
              <input
                type="checkbox"
                checked={b.on}
                disabled={disabled}
                onChange={() => driver.act((f) => f.assistant_set_basic(b.key, !b.on))}
              />
              <span>{b.label}</span>
            </label>
          ))}
        </div>
      </article>

      <article class="quest" data-afk="learning">
        <header><b>学习助手</b></header>
        <div class="choices" style={{ alignItems: 'center' }}>
          <select value={learnIdx} onChange={(e) => setLearnIdx(Number(e.currentTarget.value))}>
            {LEARNING_OPTIONS.map((label, i) => <option key={label} value={i}>{label}</option>)}
          </select>
          <button class="chip on" onClick={() => driver.act((f) => f.assistant_learning(learnIdx))}>快捷学习</button>
        </div>
      </article>

      <article class="quest" data-afk="exchange">
        <header><b>兑换助手</b></header>
        <div class="choices" style={{ alignItems: 'center' }}>
          <select value={exIdx} onChange={(e) => setExIdx(Number(e.currentTarget.value))}>
            {EXCHANGE_OPTIONS.map((label, i) => <option key={label} value={i}>{label}</option>)}
          </select>
          <button class="chip on" onClick={() => driver.act((f) => f.assistant_exchange(exIdx, true))}>开始兑换</button>
          <button class="chip" onClick={() => driver.act((f) => f.assistant_exchange(0, false))}>停止兑换</button>
        </div>
      </article>
    </div>
  );
}

/** 技能助手 tab — 攻击技能 & 辅助技能 (F1–F10 快捷栏). */
export function AssistantSkillsTab({ driver, config, scene }: { driver: GameDriver; config: AssistantConfigView; scene: SceneView }) {
  if (!config.synchronized) return <SyncNotice />;
  const skillName = (quick: number) => {
    const id = scene.quick_skills[quick];
    const name = scene.skills.find((s) => s.id === id)?.name;
    return name ? `F${quick + 1} ${name}` : `F${quick + 1}`;
  };
  return (
    <div data-afk="skills">
      <article class="quest">
        <header><b>攻击技能</b><span class="meta">从 F1–F10 快捷栏选取</span></header>
        {config.attack_slots.map((slot, index) => (
          <SkillSlotRow key={`atk-${index}`} driver={driver} support={false} index={index} slot={slot} scene={scene} skillName={skillName} />
        ))}
      </article>
      <article class="quest">
        <header><b>辅助技能</b><span class="meta">增益 / 恢复 / 召唤</span></header>
        {config.support_slots.map((slot, index) => (
          <SkillSlotRow key={`sup-${index}`} driver={driver} support={true} index={index} slot={slot} scene={scene} skillName={skillName} />
        ))}
      </article>
    </div>
  );
}

/** 保护助手 tab — 自动吃药 + 自动打坐 + 自动逃跑 + 效率保护. */
export function AssistantProtectionTab({
  driver,
  config,
  bagMedicines,
}: {
  driver: GameDriver;
  config: AssistantConfigView;
  bagMedicines: string[];
}) {
  if (!config.synchronized) return <SyncNotice />;
  const pages = config.pages;
  return (
    <div data-afk="protection">
      <datalist id="afk-bag-medicines">
        {bagMedicines.map((name) => <option key={name} value={name} />)}
      </datalist>

      <article class="quest">
        <header>
          <b>自动吃药</b>
          <label class="afk-check">
            <input
              type="checkbox"
              checked={config.medicine_enabled}
              onChange={() => driver.act((f) => f.assistant_set_medicine_master(!config.medicine_enabled))}
            />
            <span>{config.medicine_enabled ? '已开启' : '已关闭'}</span>
          </label>
        </header>
        {config.medicine.map((m, row) => (
          <div key={m.label} class="afk-row">
            <label class="afk-check" style={{ minWidth: '64px' }}>
              <input
                type="checkbox"
                checked={m.enabled}
                onChange={() => driver.act((f) => f.assistant_set_medicine(row, !m.enabled, m.threshold, m.interval, m.item))}
              />
              <span>{m.label}</span>
            </label>
            <span class="meta">&lt;</span>
            <input
              class="chip"
              style={{ width: '50px' }}
              inputMode="numeric"
              value={m.threshold}
              onInput={(e) => driver.act((f) => f.assistant_set_medicine(row, m.enabled, Number(e.currentTarget.value) || 0, m.interval, m.item))}
            />
            <span class="meta">%</span>
            <input
              class="chip"
              style={{ width: '48px' }}
              inputMode="numeric"
              value={m.interval}
              onInput={(e) => driver.act((f) => f.assistant_set_medicine(row, m.enabled, m.threshold, Number(e.currentTarget.value) || 0, m.item))}
            />
            <span class="meta">秒</span>
            <input
              class="chip"
              list="afk-bag-medicines"
              style={{ flex: 1, minWidth: '88px' }}
              placeholder="药品名称"
              value={m.item}
              onInput={(e) => driver.act((f) => f.assistant_set_medicine(row, m.enabled, m.threshold, m.interval, e.currentTarget.value))}
            />
          </div>
        ))}
      </article>

      <article class="quest">
        <header>
          <b>自动打坐</b>
          <label class="afk-check">
            <input
              type="checkbox"
              checked={config.meditation_enabled}
              onChange={() => driver.act((f) => f.assistant_set_meditation(!config.meditation_enabled))}
            />
            <span>{config.meditation_enabled ? '已开启' : '已关闭'}</span>
          </label>
        </header>
        {pages.meditation.map((m, row) => (
          <div key={m.label} class="afk-row">
            <label class="afk-check" style={{ minWidth: '72px' }}>
              <input
                type="checkbox"
                checked={m.enabled}
                onChange={() => driver.act((f) => f.assistant_set_meditation_row(row, !m.enabled, m.threshold))}
              />
              <span>{m.label}</span>
            </label>
            <span class="meta">低于</span>
            <input
              class="chip"
              style={{ width: '56px' }}
              inputMode="numeric"
              value={m.threshold}
              onInput={(e) => driver.act((f) => f.assistant_set_meditation_row(row, m.enabled, Number(e.currentTarget.value) || 0))}
            />
            <span class="meta">% 打坐恢复</span>
          </div>
        ))}
      </article>

      <article class="quest">
        <header>
          <b>自动逃跑</b>
          <label class="afk-check" data-action="escape">
            <input
              type="checkbox"
              checked={config.escape_enabled}
              onChange={() => driver.act((f) => f.assistant_set_escape(!config.escape_enabled))}
            />
            <span>{config.escape_enabled ? '已开启' : '已关闭'}</span>
          </label>
        </header>
        <div class="choices">
          {pages.escape.map((c, row) => (
            <button key={c.key} class={c.on ? 'chip on' : 'chip'} onClick={() => driver.act((f) => f.assistant_set_escape_color(row, !c.on))}>
              {c.label}
            </button>
          ))}
        </div>
      </article>

      <article class="quest">
        <header>
          <b>效率保护</b>
          <label class="afk-check">
            <input
              type="checkbox"
              checked={pages.efficiency_enabled}
              onChange={() => driver.act((f) => f.assistant_set_efficiency(!pages.efficiency_enabled, pages.efficiency_interval))}
            />
            <span>{pages.efficiency_enabled ? '已开启' : '已关闭'}</span>
          </label>
        </header>
        <div class="choices" style={{ alignItems: 'center' }}>
          <span class="meta">无收益超时切换：</span>
          <select value={pages.efficiency_interval} onChange={(e) => driver.act((f) => f.assistant_set_efficiency(pages.efficiency_enabled, Number(e.currentTarget.value)))}>
            {Array.from(pages.efficiency_intervals, (s) => <option key={s} value={s}>{s}秒</option>)}
          </select>
        </div>
      </article>
    </div>
  );
}

/** 过滤助手 tab — 怪物颜色等级 + 拾取/打怪/采集/挖矿 4 组名称过滤. */
export function AssistantFiltersTab({ driver, config, scene }: { driver: GameDriver; config: AssistantConfigView; scene: SceneView }) {
  if (!config.synchronized) return <SyncNotice />;
  const pages = config.pages;
  const none = pages.attack_grades.length === 5 && pages.attack_grades.every(g => !g.on);
  const nearbyFor = (activity: number): string[] => {
    // 0 拾取, 4 打怪, 2 采集, 3 挖矿
    const list = scene.entities
      .filter((e) => {
        if (activity === 4) return e.kind === 'enemy';
        if (activity === 0) return e.kind === 'drop' || e.kind === 'item' || e.interaction === 4;
        if (activity === 3) return e.interaction === 5 || resourceLook(e) === 'stone' || resourceLook(e) === 'ore';
        if (activity === 2) return e.interaction === 6 || resourceLook(e) === 'herb' || resourceLook(e) === 'spring' || resourceLook(e) === 'wood';
        return false;
      })
      .map((e) => e.name);
    return [...new Set(list)].slice(0, 8);
  };
  return (
    <div data-afk="filters">
      {pages.attack_grades.length > 0 && (
        <article class="quest">
          <header><b>攻击怪物品质</b>
            <button class="chip" disabled={!config.editable} onClick={() => driver.act(f => f.assistant_select_all_grades())}>{none ? '恢复全选' : '全选'}</button>
          </header>
          <p class="meta">只攻击勾选的品质。关闭名称过滤后仍按品质筛选。</p>
          <div class="choices">
            {pages.attack_grades.map((g, row) => (
              <button key={g.key} class={g.on ? 'chip on' : 'chip'} onClick={() => driver.act((f) => f.assistant_set_attack_grade(row, !g.on))}>
                {g.label}
              </button>
            ))}
          </div>
        </article>
      )}
      {pages.legacy_filters.map((lf) => (
        <article key={lf.activity} class="quest">
          <header><b>{lf.title}（旧规则）</b></header>
          {lf.details.map((d, i) => <p key={i} class="meta">{d}</p>)}
          <button class="chip" onClick={() => driver.act((f) => f.assistant_discard_legacy_filter(lf.activity))}>清除旧规则</button>
        </article>
      ))}
      {pages.filters.map((group) => (
        <FilterGroup
          key={group.activity}
          driver={driver}
          activity={group.activity}
          title={group.title}
          caption={group.caption}
          enabled={group.enabled}
          lines={group.lines}
          nearby={nearbyFor(group.activity)}
        />
      ))}
    </div>
  );
}

/** 聊天助手 tab — 自动喊话. */
export function AssistantChatTab({ driver, config }: { driver: GameDriver; config: AssistantConfigView }) {
  if (!config.synchronized) return <SyncNotice />;
  const pages = config.pages;
  return (
    <article class="quest" data-afk="chat">
      <header>
        <b>自动喊话</b>
        <label class="afk-check">
          <input
            type="checkbox"
            checked={pages.chat_enabled}
            onChange={() => driver.act((f) => f.assistant_set_chat(!pages.chat_enabled, pages.chat_channel, pages.chat_interval, pages.chat_lines))}
          />
          <span>{pages.chat_enabled ? '已开启' : '已关闭'}</span>
        </label>
      </header>
      <div class="choices" style={{ alignItems: 'center' }}>
        <span class="meta">频道</span>
        <select value={pages.chat_channel} onChange={(e) => driver.act((f) => f.assistant_set_chat(pages.chat_enabled, Number(e.currentTarget.value), pages.chat_interval, pages.chat_lines))}>
          {pages.chat_channels.map((label, idx) => <option key={label} value={idx}>{label}</option>)}
        </select>
        <span class="meta">间隔</span>
        <input
          class="chip"
          style={{ width: '64px' }}
          inputMode="numeric"
          value={pages.chat_interval}
          onInput={(e) => driver.act((f) => f.assistant_set_chat(pages.chat_enabled, pages.chat_channel, Number(e.currentTarget.value) || 30, pages.chat_lines))}
        />
        <span class="meta">秒</span>
      </div>
      <textarea
        class="chip"
        style={{ width: '100%', height: '92px', borderRadius: '10px', padding: '8px 10px' }}
        placeholder="每行一句喊话内容，按顺序循环发送"
        value={pages.chat_lines}
        onInput={(e) => driver.act((f) => f.assistant_set_chat(pages.chat_enabled, pages.chat_channel, pages.chat_interval, e.currentTarget.value))}
      />
    </article>
  );
}

function SkillSlotRow({
  driver,
  support,
  index,
  slot,
  scene,
  skillName,
}: {
  driver: GameDriver;
  support: boolean;
  index: number;
  slot: { quick: number; interval_seconds: number; disabled: boolean };
  scene: SceneView;
  skillName: (q: number) => string;
}) {
  return (
    <div class="afk-row" data-attack-slot={support ? undefined : index} data-support-slot={support ? index : undefined}>
      <label class="afk-check" style={{ minWidth: '52px' }}>
        <input
          type="checkbox"
          checked={!slot.disabled}
          onChange={() => driver.act((f) => f.assistant_toggle_skill_slot(support, index))}
        />
        <span>槽{index + 1}</span>
      </label>
      <select
        style={{ flex: 1 }}
        value={slot.quick}
        data-attack-quick={support ? undefined : index}
        onChange={(e) => driver.act((f) => f.assistant_set_skill_slot(support, index, Number(e.currentTarget.value)))}
      >
        <option value={-1}>（未设置）</option>
        {scene.quick_skills.map((id, quick) => (id ? <option key={quick} value={quick}>{skillName(quick)}</option> : null))}
      </select>
      <select
        value={slot.interval_seconds}
        data-attack-interval={support ? undefined : index}
        onChange={(e) => driver.act((f) => f.assistant_set_skill_interval(support, index, Number(e.currentTarget.value)))}
      >
        {[0, 1, 2, 3, 5, 8, 10, 30, 60].map((s) => <option key={s} value={s}>{s ? `${s}秒` : '不限'}</option>)}
      </select>
    </div>
  );
}

function FilterGroup(props: {
  driver: GameDriver;
  activity: number;
  title: string;
  caption: string;
  enabled: boolean;
  lines: string;
  nearby: string[];
}) {
  const { driver, activity, title, caption, enabled, lines, nearby } = props;
  const [typed, setTyped] = useState('');
  const names = lines.split('\n').map((l) => l.trim()).filter(Boolean);
  const toggleName = (name: string) => {
    const next = names.includes(name) ? names.filter((n) => n !== name) : [...names, name];
    driver.act((f) => f.assistant_set_filter_lines(activity, next.join('\n')));
  };
  const placeholder = activity === 0 ? '输入物品名' : activity === 2 ? '输入药草名' : activity === 3 ? '输入矿藏/灵石名' : '输入怪物名';
  return (
    <article class="quest" data-filter={activity}>
      <header>
        <b>{title}</b>
        <label class="afk-check" data-filter-enabled={activity}>
          <input
            type="checkbox"
            checked={enabled}
            onChange={() => driver.act((f) => f.assistant_set_filter_enabled(activity, !enabled))}
          />
          <span>{enabled ? '启用' : '关闭'}</span>
        </label>
      </header>
      <p class="meta">{caption}</p>
      {enabled && !names.length && <p role="alert" style={{color:'var(--danger)'}}>名单为空，这一类目标会全部跳过。请添加全名或关闭过滤。</p>}
      {enabled && (
        <div class="choices">
          {[...new Set([...names, ...nearby])].map((name) => (
            <button key={name} class={names.includes(name) ? 'chip on' : 'chip'} data-filter-name={name} onClick={() => toggleName(name)}>
              {name}
            </button>
          ))}
          <form
            class="choices"
            style={{ width: '100%', marginTop: '4px' }}
            onSubmit={(e) => {
              e.preventDefault();
              if (typed.trim() && !names.includes(typed.trim())) toggleName(typed.trim());
              setTyped('');
            }}
          >
            <input class="chip" style={{ flex: 1 }} name={`filter-add-${activity}`} placeholder={placeholder} value={typed} onInput={(e) => setTyped(e.currentTarget.value)} />
            <button class="chip" type="submit" data-filter-add={activity}>添加</button>
          </form>
        </div>
      )}
    </article>
  );
}
