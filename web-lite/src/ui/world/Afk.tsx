import { useEffect, useState } from 'preact/hooks';
import type { PlayView, SceneView, SheetView } from '../../generated/facade/xlqy_web_facade.js';
import type { GameDriver } from '../../app/driver';
import {
  AssistantBasicTab,
  AssistantChatTab,
  AssistantFiltersTab,
  AssistantProtectionTab,
  AssistantSkillsTab,
} from './AssistantSettings';

type AfkTab = 'basic' | 'skills' | 'protection' | 'filters' | 'chat' | 'stats' | 'offline';

const TABS: ReadonlyArray<[AfkTab, string]> = [
  ['basic', '基本设置'],
  ['skills', '技能助手'],
  ['protection', '保护助手'],
  ['filters', '过滤助手'],
  ['chat', '聊天助手'],
  ['stats', '助手统计'],
  ['offline', '离线挂机'],
];

/** 仙侣助手: matches the desktop PC client's tabbed layout + pinned footer (启动 / 应用设置 / 关闭助手). */
export function AfkSheet({
  driver,
  play,
  scene,
  sheet,
  onClose,
}: {
  driver: GameDriver;
  play: PlayView;
  scene: SceneView;
  sheet?: SheetView | null;
  onClose: () => void;
}) {
  const [tab, setTab] = useState<AfkTab>('basic');
  const assistant = play.assistant;
  const config = assistant.config;
  const afk = play.afk;

  useEffect(() => {
    if (tab === 'offline' && !afk.loaded && !afk.pending) {
      driver.act((f) => f.afk_open());
    }
  }, [tab, afk.loaded, afk.pending]);

  const commissions = afk.commission_targets.map((target, i) => ({
    target,
    map: afk.commission_maps[i] ?? '',
    kind: afk.commission_kinds[i] ?? 0,
    progress: afk.commission_progress[i] ?? 0,
    required: afk.commission_required[i] ?? 0,
    reward: afk.commission_rewards[i] ?? '',
    state: afk.commission_states[i] ?? 0,
  }));

  const bagMedicines = sheet
    ? [...new Set(sheet.bag.filter((i) => i.usable).map((i) => i.name))]
    : [];

  return (
    <section class="sheet afk-sheet" data-sheet="afk">
      <header>
        <div style={{ display: 'flex', alignItems: 'center', gap: '8px' }}>
          <b>仙侣助手</b>
          <span class="meta" data-afk-status>{assistant.status}</span>
        </div>
        <button class="close" data-action="close-sheet" aria-label="关闭" onClick={onClose}>✕</button>
      </header>

      <div class="afk-tabs" role="tablist">
        {TABS.map(([id, label]) => (
          <button
            key={id}
            role="tab"
            aria-selected={tab === id}
            class={tab === id ? 'chip on' : 'chip'}
            data-afk-tab={id}
            onClick={() => setTab(id)}
          >
            {label}
          </button>
        ))}
      </div>

      <div class="afk-body">
        {tab === 'basic' && <AssistantBasicTab driver={driver} config={config} />}
        {tab === 'skills' && <AssistantSkillsTab driver={driver} config={config} scene={scene} />}
        {tab === 'protection' && (
          <AssistantProtectionTab driver={driver} config={config} bagMedicines={bagMedicines} />
        )}
        {tab === 'filters' && <AssistantFiltersTab driver={driver} config={config} scene={scene} />}
        {tab === 'chat' && <AssistantChatTab driver={driver} config={config} />}

        {tab === 'stats' && (
          <article class="quest" data-afk="battle">
            <header>
              <b>助手统计</b>
              <span class="meta">{assistant.running ? '运行中' : '未启动'}</span>
            </header>
            {assistant.statistics.length === 0 && <p class="meta">暂无挂机统计数据</p>}
            {assistant.statistics.map((row) => (
              <p key={row.label} class="meta">{row.label}：{row.value}</p>
            ))}
            <div class="choices" style={{ marginTop: '6px' }}>
              <button class="chip" onClick={() => driver.act((f) => f.assistant_statistics_action(false))}>刷新统计</button>
              <button class="chip" onClick={() => driver.act((f) => f.assistant_statistics_action(true))}>清空统计</button>
            </div>
          </article>
        )}

        {tab === 'offline' && (
          <article class="quest" data-afk="offline">
            <header>
              <b>离线挂机</b>
              <span class="meta">循环 {afk.cycle_done_today}/{afk.cycle_max}</span>
            </header>
            {!afk.loaded && (
              <button class="chip" data-action="afk-open" onClick={() => driver.act((f) => f.afk_open())}>
                {afk.pending ? '读取中…' : '读取挂机'}
              </button>
            )}
            {afk.loaded && (
              <>
                <button
                  class={afk.offline_enabled ? 'ghost' : 'primary'}
                  data-afk-toggle="offline"
                  disabled={afk.pending}
                  onClick={() => driver.act((f) => f.afk_set_offline(!afk.offline_enabled))}
                >
                  {afk.offline_enabled ? '关闭离线挂机' : '开启离线挂机'}
                </button>
                <p class="meta">效率 {afk.offline_percent}% · 每小时 {afk.gold_per_hour} 金 · {afk.numen_per_hour} 灵力</p>
                {commissions.length > 0 && (
                  <div class="commissions">
                    <p class="meta"><b>每日委托</b></p>
                    {commissions.map((c, i) => (
                      <p key={i} class="meta" data-commission={c.target}>
                        {c.kind === 1 ? '采集' : '讨伐'} {c.target}（{c.map}）{c.progress}/{c.required}
                        {c.reward ? ` · ${c.reward}` : ''}{c.state >= 2 ? ' · 已完成' : ''}
                      </p>
                    ))}
                  </div>
                )}
                {afk.has_report && (
                  <p class="meta" data-afk-report>
                    上次结算：{afk.report_gold} 金 · {afk.report_numen} 灵力
                    {afk.report_item_names.length > 0 ? ` · ${afk.report_item_names.map((n, i) => `${n}×${afk.report_item_counts[i] ?? 0}`).join('，')}` : ''}
                  </p>
                )}
              </>
            )}
            {afk.message && <p class="meta" data-afk-message>{afk.message}</p>}
          </article>
        )}
      </div>

      <footer class="afk-footer">
        {config.activities.some(a => a.key === '4' && a.on) && config.pages.attack_grades.length === 5 && config.pages.attack_grades.every(g => !g.on) && (
          <div role="alert" style={{color:'var(--danger)'}}>未选品质，无法打怪！
            <button class="chip" disabled={!config.editable} onClick={() => driver.act(f => f.assistant_select_all_grades())}>恢复全选</button>
          </div>
        )}
        {config.problem && <p class="status" style={{ margin: 0, width: '100%' }}>{config.problem}</p>}
        {!config.problem && config.dirty && (
          <p class="meta" style={{ margin: 0, width: '100%', color: 'var(--gold)' }}>
            有未保存修改，请点击「应用设置」生效
          </p>
        )}
        {!config.problem && !config.dirty && config.feedback && (
          <p class="meta" data-settings-feedback style={{ margin: 0, width: '100%' }}>{config.feedback}</p>
        )}
        <div class="afk-footer-row">
          <label class="afk-run-check" data-action={assistant.running ? 'battle-stop' : 'battle-start'}>
            <input
              type="checkbox"
              checked={assistant.running} disabled={!assistant.running && (!config.synchronized || config.dirty || config.saving)}
              onChange={() => driver.act((f) => (assistant.running ? f.assistant_stop() : f.assistant_start()))}
            />
            <span>启动仙侣助手（Ctrl+K）</span>
          </label>
          <div class="choices" style={{ marginLeft: 'auto' }}>
            {config.dirty && (
              <button class="chip" data-action="settings-revert" onClick={() => driver.act((f) => f.assistant_revert())}>
                还原
              </button>
            )}
            <button
              class={config.dirty ? 'primary' : 'chip'}
              style={config.dirty ? { height: '32px', padding: '0 12px', fontSize: '12px' } : undefined}
              data-action="settings-save"
              disabled={!config.synchronized || !config.can_save || config.saving}
              onClick={() => driver.act((f) => f.assistant_save())}
            >
              {config.saving ? '保存中…' : config.dirty ? '应用设置*' : '应用设置'}
            </button>
            <button class="chip" data-action="assistant-close" onClick={onClose}>关闭助手</button>
          </div>
        </div>
      </footer>
    </section>
  );
}
